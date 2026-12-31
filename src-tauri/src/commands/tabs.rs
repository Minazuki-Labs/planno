use rusqlite::params;
use tauri::State;
use crate::models::{DbState, EventTabItem, EventTabType, ParticipantTabSettings};

#[tauri::command]
pub fn get_event_tabs(state: State<DbState>, event_id: String) -> Result<Vec<EventTabItem>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, event_id, tab_type, label, position, settings FROM event_tabs WHERE event_id = ?1 ORDER BY position ASC")
        .map_err(|e| e.to_string())?;

    let tab_iter = stmt
        .query_map(params![event_id], |row| {
            let tab_type_str: String = row.get(2)?;
            let tab_type = EventTabType::from_str(&tab_type_str).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(std::io::ErrorKind::Other, e))))?;

            let settings = if tab_type == EventTabType::Participant {
                let settings_str: String = row.get(5).unwrap_or_else(|_| "{}".to_string());
                Some(serde_json::from_str(&settings_str).unwrap_or_default())
            } else {
                None
            };

            Ok(EventTabItem {
                id: row.get(0)?,
                event_id: row.get(1)?,
                tab_type,
                label: row.get(3)?,
                position: row.get(4)?,
                settings,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut tabs = Vec::new();
    for tab in tab_iter {
        tabs.push(tab.map_err(|e| e.to_string())?);
    }

    Ok(tabs)
}

#[tauri::command]
pub fn create_event_tab(state: State<DbState>, item: EventTabItem) -> Result<(), String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    
    let settings_to_save = if item.tab_type == EventTabType::Participant {
        item.settings.clone().unwrap_or_default()
    } else {
        ParticipantTabSettings::default()
    };
    let settings_str = serde_json::to_string(&settings_to_save).map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO event_tabs (id, event_id, tab_type, label, position, settings) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            item.id,
            item.event_id,
            item.tab_type.as_str(),
            item.label,
            item.position,
            settings_str
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn update_event_tab(state: State<DbState>, item: EventTabItem) -> Result<(), String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    
    let settings_to_save = if item.tab_type == EventTabType::Participant {
        item.settings.unwrap_or_default()
    } else {
        ParticipantTabSettings::default()
    };
    
    let settings_str = serde_json::to_string(&settings_to_save).map_err(|e| e.to_string())?;

    conn.execute(
        "UPDATE event_tabs SET label = ?1, position = ?2, settings = ?3 WHERE id = ?4",
        params![item.label, item.position, settings_str, item.id],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn reorder_event_tabs(state: State<DbState>, items: Vec<EventTabItem>) -> Result<(), String> {
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    {
        let mut stmt = tx.prepare(
            "UPDATE event_tabs SET position = ?1 WHERE id = ?2"
        ).map_err(|e| e.to_string())?;

        for item in items {
            stmt.execute(params![item.position, item.id])
                .map_err(|e| e.to_string())?;
        }
    }

    tx.commit().map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn delete_event_tab(state: State<DbState>, tab_id: String) -> Result<(), String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM event_tabs WHERE id = ?1", params![tab_id])
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use rusqlite::Connection;

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init db");
        conn.execute(
            "INSERT INTO events (id, name, event_date, last_edited, location) VALUES (?1, ?2, ?3, ?4, ?5)",
            params!["evt-1", "Test Event", "2026-12-31", "2026-12-31", "Hall"],
        )
        .expect("insert event");
        conn
    }

    #[test]
    fn event_tab_type_roundtrip_and_invalid() {
        for (tab_type, raw) in [
            (EventTabType::Schedule, "schedule"),
            (EventTabType::Participant, "participant"),
            (EventTabType::Budget, "budget"),
            (EventTabType::Committee, "committee"),
        ] {
            assert_eq!(tab_type.as_str(), raw);
            assert_eq!(EventTabType::from_str(raw).unwrap(), tab_type);
        }
        assert!(EventTabType::from_str("unknown").is_err());
    }

    #[test]
    fn participant_tab_settings_defaults_groups_enabled_true() {
        let parsed: ParticipantTabSettings = serde_json::from_str("{}").unwrap();
        assert!(parsed.groups_enabled);

        let disabled: ParticipantTabSettings =
            serde_json::from_str(r#"{"groupsEnabled":false}"#).unwrap();
        assert!(!disabled.groups_enabled);
    }

    #[test]
    fn dynamic_tabs_crud_and_cascade_delete() {
        let conn = setup_db();

        // Create schedule and participant tabs
        conn.execute(
            "INSERT INTO event_tabs (id, event_id, tab_type, label, position, settings) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params!["tab-1", "evt-1", "schedule", "Schedule", 1, "{}"],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO event_tabs (id, event_id, tab_type, label, position, settings) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params!["tab-2", "evt-1", "participant", "Participants", 0, r#"{"groupsEnabled":false}"#],
        )
        .unwrap();

        // Ordered by position ASC
        let mut stmt = conn
            .prepare("SELECT id, tab_type, label, settings FROM event_tabs WHERE event_id = ?1 ORDER BY position ASC")
            .unwrap();
        let rows: Vec<(String, String, String, String)> = stmt
            .query_map(params!["evt-1"], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        drop(stmt);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "tab-2");
        assert_eq!(rows[0].1, "participant");
        let settings: ParticipantTabSettings = serde_json::from_str(&rows[0].3).unwrap();
        assert!(!settings.groups_enabled);

        // Insert a group and participant referencing the tab
        conn.execute(
            "INSERT INTO groups (id, event_tab_id, name, position) VALUES (?1, ?2, ?3, ?4)",
            params!["grp-1", "tab-2", "Alpha", 0],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO participants (id, event_tab_id, group_id, name, role) VALUES (?1, ?2, ?3, ?4, ?5)",
            params!["p-1", "tab-2", "grp-1", "Alice", "member"],
        )
        .unwrap();

        // Update label & position
        conn.execute(
            "UPDATE event_tabs SET label = ?1, position = ?2 WHERE id = ?3",
            params!["Roster", 2, "tab-2"],
        )
        .unwrap();
        let updated_label: String = conn
            .query_row("SELECT label FROM event_tabs WHERE id = ?1", params!["tab-2"], |r| r.get(0))
            .unwrap();
        assert_eq!(updated_label, "Roster");

        // Insert an activity referencing the schedule tab
        conn.execute(
            "INSERT INTO activities (id, event_tab_id, title, day_date, start_time, end_time, color, description, person_in_charge) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params!["act-1", "tab-1", "Opening", "2026-12-31", "09:00", "10:00", "#6366f1", "Welcome", "Host"],
        )
        .unwrap();
        let activity_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM activities WHERE event_tab_id = ?1", params!["tab-1"], |r| r.get(0))
            .unwrap();
        assert_eq!(activity_count, 1);

        // Deleting schedule tab cascades to activities
        conn.execute("DELETE FROM event_tabs WHERE id = ?1", params!["tab-1"])
            .unwrap();
        let activity_count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM activities WHERE event_tab_id = ?1", params!["tab-1"], |r| r.get(0))
            .unwrap();
        assert_eq!(activity_count_after, 0);

        // Deleting participant tab cascades to groups and participants
        conn.execute("DELETE FROM event_tabs WHERE id = ?1", params!["tab-2"])
            .unwrap();
        let group_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM groups WHERE event_tab_id = ?1", params!["tab-2"], |r| r.get(0))
            .unwrap();
        let participant_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM participants WHERE event_tab_id = ?1", params!["tab-2"], |r| r.get(0))
            .unwrap();
        assert_eq!(group_count, 0);
        assert_eq!(participant_count, 0);
    }
}
