//! Общая фиксация сообщений: параллельные отправки попадают на диск одной транзакцией.

use crate::{StorageError, redb_err, tables::MESSAGES_TIMELINE_TABLE};
use redb::Database;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Ключ в журнале и уже зашифрованная запись.
pub(crate) type SealedMessage = ([u8; 48], Vec<u8>);
type Outcome = Arc<Mutex<Option<Result<(), String>>>>;

struct Job {
    records: Vec<SealedMessage>,
    outcome: Outcome,
}

/// Пока одна транзакция пишется на диск, следующие записи копятся в очереди. Тот, кто первым
/// получит право писать, фиксирует их все. Каждый вызов ждет, пока его записи окажутся на диске.
#[derive(Default)]
pub(crate) struct MessageCommitQueue {
    waiting: Mutex<Vec<Job>>,
    writer: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MessageCommitQueue {
    /// Возвращает `true`, если транзакцию выполнил этот вызов, и `false`, если записи
    /// зафиксировал другой.
    pub(crate) fn commit(
        &self,
        db: &Database,
        records: Vec<SealedMessage>,
    ) -> Result<bool, StorageError> {
        let outcome = Outcome::default();
        lock(&self.waiting).push(Job {
            records,
            outcome: Arc::clone(&outcome),
        });

        let _writer = lock(&self.writer);
        if let Some(done) = lock(&outcome).take() {
            return done.map(|()| false).map_err(StorageError::Redb);
        }
        let jobs = std::mem::take(&mut *lock(&self.waiting));
        let result = write_jobs(db, &jobs).map_err(|e| e.to_string());
        for job in &jobs {
            *lock(&job.outcome) = Some(result.clone());
        }
        // Пусто бывает, только если прошлый писатель упал, забрав эту запись из очереди
        lock(&outcome)
            .take()
            .unwrap_or_else(|| Err("запись прервана".to_string()))
            .map(|()| true)
            .map_err(StorageError::Redb)
    }
}

fn write_jobs(db: &Database, jobs: &[Job]) -> Result<(), StorageError> {
    let txn = db.begin_write().map_err(redb_err)?;
    {
        let mut table = txn.open_table(MESSAGES_TIMELINE_TABLE).map_err(redb_err)?;
        for (key, sealed) in jobs.iter().flat_map(|job| &job.records) {
            table.insert(*key, sealed.as_slice()).map_err(redb_err)?;
        }
    }
    txn.commit().map_err(redb_err)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use redb::ReadableTableMetadata;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn parallel_commits_all_reach_the_disk_in_fewer_transactions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.redb");
        let transactions = AtomicUsize::new(0);
        {
            let db = Database::create(&path).unwrap();
            let queue = MessageCommitQueue::default();
            // Очередь заполняется, пока право записи занято: все попадут в одну транзакцию
            let writer = lock(&queue.writer);
            std::thread::scope(|scope| {
                for id in 0..16u8 {
                    let (queue, db, transactions) = (&queue, &db, &transactions);
                    scope.spawn(move || {
                        if queue.commit(db, vec![([id; 48], vec![id; 8])]).unwrap() {
                            transactions.fetch_add(1, Ordering::Relaxed);
                        }
                    });
                }
                while lock(&queue.waiting).len() < 16 {
                    std::thread::yield_now();
                }
                drop(writer);
            });
        }
        assert_eq!(transactions.load(Ordering::Relaxed), 1);

        let db = Database::open(&path).unwrap();
        let table = db
            .begin_read()
            .unwrap()
            .open_table(MESSAGES_TIMELINE_TABLE)
            .unwrap();
        assert_eq!(table.len().unwrap(), 16);
        for id in 0..16u8 {
            assert_eq!(table.get([id; 48]).unwrap().unwrap().value(), [id; 8]);
        }
    }
}
