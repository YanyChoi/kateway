use std::sync::Arc;

use anyhow::Result;
use tokio::sync::Mutex;
use tracing::warn;

use crate::entry::AuditEntry;

/// Buffered audit log collector. Accumulates entries and flushes them in batches.
pub struct AuditBuffer {
    entries: Arc<Mutex<Vec<AuditEntry>>>,
    capacity: usize,
}

impl AuditBuffer {
    pub fn new(capacity: usize) -> Self {
        AuditBuffer {
            entries: Arc::new(Mutex::new(Vec::with_capacity(capacity))),
            capacity,
        }
    }

    /// Add an audit entry to the buffer. Returns the batch if buffer is full.
    pub async fn push(&self, entry: AuditEntry) -> Option<Vec<AuditEntry>> {
        let mut entries = self.entries.lock().await;
        entries.push(entry);
        if entries.len() >= self.capacity {
            let batch = std::mem::replace(&mut *entries, Vec::with_capacity(self.capacity));
            Some(batch)
        } else {
            None
        }
    }

    /// Flush all buffered entries regardless of capacity.
    pub async fn flush(&self) -> Vec<AuditEntry> {
        let mut entries = self.entries.lock().await;
        std::mem::replace(&mut *entries, Vec::with_capacity(self.capacity))
    }

    /// Write entries to a local file as JSON lines (fallback when control plane is unreachable).
    pub async fn write_to_file(entries: &[AuditEntry], path: &std::path::Path) -> Result<()> {
        use tokio::io::AsyncWriteExt;

        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .await?;

        for entry in entries {
            let line = match serde_json::to_string(entry) {
                Ok(json) => json,
                Err(e) => {
                    warn!("failed to serialize audit entry: {e}");
                    continue;
                }
            };
            file.write_all(line.as_bytes()).await?;
            file.write_all(b"\n").await?;
        }

        file.flush().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::AuditEntry;

    #[tokio::test]
    async fn buffer_flushes_at_capacity() {
        let buffer = AuditBuffer::new(2);

        let entry1 = AuditEntry::new("user-1", "prod", "default", "pods", "", "get");
        let result = buffer.push(entry1).await;
        assert!(result.is_none());

        let entry2 = AuditEntry::new("user-1", "prod", "default", "pods", "", "list");
        let result = buffer.push(entry2).await;
        assert!(result.is_some());
        assert_eq!(result.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn manual_flush() {
        let buffer = AuditBuffer::new(100);

        let entry = AuditEntry::new("user-1", "prod", "default", "pods", "", "get");
        buffer.push(entry).await;

        let flushed = buffer.flush().await;
        assert_eq!(flushed.len(), 1);

        let flushed = buffer.flush().await;
        assert!(flushed.is_empty());
    }
}
