use std::{path::Path, sync::Mutex, time::Duration};

use lemno_domain::{Error, StudyKind, Vocabulary, VocabularyInput, VocabularyRepository};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

mod conversation;

pub struct SqliteVocabularyRepository {
    connection: Mutex<Connection>,
}

fn storage(error: impl std::fmt::Display) -> Error {
    Error::Storage(error.to_string())
}

const SELECT: &str = "SELECT i.id, i.profile_id, i.text, i.explanation, i.example_text,
    COALESCE(s.memory_level, 0),
    (SELECT COUNT(*) FROM review_records r WHERE r.learning_item_id = i.id),
    COALESCE((SELECT SUM(COALESCE(u.manual_usage_count, u.ai_usage_count))
        FROM usage_records u JOIN conversation_sessions c ON c.id = u.session_id
        WHERE u.learning_item_id = i.id AND c.status = 'recorded'), 0),
    i.created_at, i.updated_at, i.kind,
    (SELECT COUNT(*) FROM review_records r WHERE r.learning_item_id = i.id
        AND date(r.reviewed_at, 'localtime') = date('now', 'localtime'))
    FROM learning_items i LEFT JOIN review_states s ON s.learning_item_id = i.id";

fn row_to_vocabulary(row: &rusqlite::Row<'_>) -> rusqlite::Result<Vocabulary> {
    Ok(Vocabulary {
        id: row.get(0)?,
        profile_id: row.get(1)?,
        text: row.get(2)?,
        explanation: row.get(3)?,
        example_text: row.get(4)?,
        memory_level: row.get(5)?,
        review_count: row.get(6)?,
        usage_count: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        reviewed_today: row.get(11)?,
        kind: match row.get::<_, String>(10)?.as_str() {
            "phrase" => StudyKind::Phrase,
            _ => StudyKind::Word,
        },
    })
}

fn get(
    connection: &Connection,
    profile_id: &str,
    id: &str,
    kind: StudyKind,
) -> Result<Vocabulary, Error> {
    connection
        .query_row(
            &format!("{SELECT} WHERE i.profile_id = ?1 AND i.id = ?2 AND i.kind = ?3"),
            params![profile_id, id, kind.as_str()],
            row_to_vocabulary,
        )
        .optional()
        .map_err(storage)?
        .ok_or(Error::NotFound)
}

fn ensure_learning_profile(connection: &Connection, profile_id: &str) -> Result<(), Error> {
    if let Some(code) = profile_id
        .strip_prefix("default-")
        .filter(|code| lemno_domain::is_language_code(code))
    {
        connection
            .execute(
                "INSERT INTO learning_profiles (id, target_language_tag) VALUES (?1, ?2)
                 ON CONFLICT(id) DO NOTHING",
                params![profile_id, code],
            )
            .map_err(storage)?;
    }
    Ok(())
}

fn create_vocabulary_in(
    connection: &Connection,
    profile_id: &str,
    input: &VocabularyInput,
) -> Result<Vocabulary, Error> {
    let id = Uuid::new_v4().to_string();
    connection
        .execute(
            "INSERT INTO learning_items (id, profile_id, kind, text, explanation, example_text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                profile_id,
                input.kind.as_str(),
                input.text,
                input.explanation,
                input.example_text
            ],
        )
        .map_err(storage)?;
    connection
        .execute(
            "INSERT INTO review_states (learning_item_id) VALUES (?1)",
            [&id],
        )
        .map_err(storage)?;
    get(connection, profile_id, &id, input.kind)
}

impl SqliteVocabularyRepository {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let mut connection = Connection::open(path).map_err(storage)?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(storage)?;
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .map_err(storage)?;
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        // The write lock also serializes migration against another process opening the DB.
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let version: i64 = tx
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(storage)?;
        if version == 0 {
            tx.execute_batch(include_str!("../migrations/0001_initial.sql"))
                .map_err(storage)?;
            tx.pragma_update(None, "user_version", 1).map_err(storage)?;
        }
        if version < 2 {
            tx.execute_batch(include_str!("../migrations/0002_conversations.sql"))
                .map_err(storage)?;
            tx.pragma_update(None, "user_version", 2).map_err(storage)?;
        }
        if version < 3 {
            tx.execute_batch(include_str!("../migrations/0003_learning_languages.sql"))
                .map_err(storage)?;
            tx.pragma_update(None, "user_version", 3).map_err(storage)?;
        }
        if version < 4 {
            tx.execute_batch(include_str!(
                "../migrations/0004_conversation_candidates.sql"
            ))
            .map_err(storage)?;
            tx.pragma_update(None, "user_version", 4).map_err(storage)?;
        }
        if version < 5 {
            tx.execute_batch(include_str!("../migrations/0005_conversation_reviews.sql"))
                .map_err(storage)?;
            tx.pragma_update(None, "user_version", 5).map_err(storage)?;
        } else if version != 5 {
            return Err(Error::Storage("Unsupported database version".into()));
        }
        tx.commit().map_err(storage)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }
}

impl VocabularyRepository for SqliteVocabularyRepository {
    fn list(&self, profile_id: &str, kind: StudyKind) -> Result<Vec<Vocabulary>, Error> {
        let connection = self.connection.lock().map_err(storage)?;
        let mut statement = connection.prepare(&format!(
            "{SELECT} WHERE i.profile_id = ?1 AND i.kind = ?2 ORDER BY i.created_at DESC, i.rowid DESC"
        )).map_err(storage)?;
        statement
            .query_map(params![profile_id, kind.as_str()], row_to_vocabulary)
            .map_err(storage)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(storage)
    }

    fn create(&self, profile_id: &str, input: &VocabularyInput) -> Result<Vocabulary, Error> {
        let mut connection = self.connection.lock().map_err(storage)?;
        let tx = connection.transaction().map_err(storage)?;
        ensure_learning_profile(&tx, profile_id)?;
        let item = create_vocabulary_in(&tx, profile_id, input)?;
        tx.commit().map_err(storage)?;
        Ok(item)
    }

    fn update(
        &self,
        profile_id: &str,
        id: &str,
        input: &VocabularyInput,
    ) -> Result<Vocabulary, Error> {
        let mut connection = self.connection.lock().map_err(storage)?;
        let tx = connection.transaction().map_err(storage)?;
        let affected = tx
            .execute(
                "UPDATE learning_items SET text = ?1, explanation = ?2, example_text = ?3,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?4 AND profile_id = ?5 AND kind = ?6",
                params![
                    input.text,
                    input.explanation,
                    input.example_text,
                    id,
                    profile_id,
                    input.kind.as_str()
                ],
            )
            .map_err(storage)?;
        if affected == 0 {
            return Err(Error::NotFound);
        }
        let item = get(&tx, profile_id, id, input.kind)?;
        tx.commit().map_err(storage)?;
        Ok(item)
    }

    fn delete(&self, profile_id: &str, id: &str, kind: StudyKind) -> Result<(), Error> {
        let connection = self.connection.lock().map_err(storage)?;
        let affected = connection
            .execute(
                "DELETE FROM learning_items WHERE id = ?1 AND profile_id = ?2 AND kind = ?3",
                params![id, profile_id, kind.as_str()],
            )
            .map_err(storage)?;
        if affected == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    fn review(
        &self,
        profile_id: &str,
        id: &str,
        kind: StudyKind,
        remembered: bool,
    ) -> Result<Vocabulary, Error> {
        let mut connection = self.connection.lock().map_err(storage)?;
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let item = get(&tx, profile_id, id, kind)?;
        // Memory and conversation usage remain independent. No schedule is inferred here.
        let level = if remembered {
            (item.memory_level + 1).min(2)
        } else {
            0
        };
        tx.execute(
            "INSERT INTO review_states (learning_item_id, memory_level, last_reviewed_at)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
             ON CONFLICT(learning_item_id) DO UPDATE SET
             memory_level = excluded.memory_level, last_reviewed_at = excluded.last_reviewed_at,
             next_review_at = NULL, updated_at = excluded.last_reviewed_at",
            params![id, level],
        )
        .map_err(storage)?;
        tx.execute(
            "INSERT INTO review_records
             (id, learning_item_id, rating, memory_level_after, reviewed_at)
             VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
            params![Uuid::new_v4().to_string(), id, i64::from(remembered), level],
        )
        .map_err(storage)?;
        let item = get(&tx, profile_id, id, kind)?;
        tx.commit().map_err(storage)?;
        Ok(item)
    }
}
