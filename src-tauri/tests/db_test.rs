use planno_lib::db::init_db;
use rusqlite::{params, Connection};

fn setup_test_db() -> Connection {
    let conn = Connection::open_in_memory().expect("Failed to open in-memory DB");
    init_db(&conn).expect("Failed to initialize database schema");
    conn
}

#[test]
fn test_init_db_creates_tables() {
    let conn = setup_test_db();

    let mut stmt = conn
        .prepare("SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('events', 'event_tabs', 'activities', 'groups', 'participants')")
        .expect("Query failed");
    let count: i64 = stmt.query_row([], |row| row.get(0)).unwrap();
    assert_eq!(count, 5);
}

#[test]
fn test_event_crud_operations() {
    let conn = setup_test_db();

    // Create event
    conn.execute(
        "INSERT INTO events (id, name, event_date, last_edited, location) VALUES (?1, ?2, ?3, ?4, ?5)",
        params!["e1", "Hackathon", "2026/10/01", "2026-09-01T00:00:00Z", "Hall B"],
    ).unwrap();

    // Query event
    let name: String = conn
        .query_row("SELECT name FROM events WHERE id = ?1", params!["e1"], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Hackathon");

    // Update event
    conn.execute(
        "UPDATE events SET name = ?1 WHERE id = ?2",
        params!["Hackathon 2026", "e1"],
    ).unwrap();
    let updated_name: String = conn
        .query_row("SELECT name FROM events WHERE id = ?1", params!["e1"], |r| r.get(0))
        .unwrap();
    assert_eq!(updated_name, "Hackathon 2026");

    // Delete event
    conn.execute("DELETE FROM events WHERE id = ?1", params!["e1"]).unwrap();
    let count: i64 = conn
        .query_row("SELECT count(*) FROM events WHERE id = ?1", params!["e1"], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn test_cascade_delete_on_event() {
    let conn = setup_test_db();

    // Insert event and tabs
    conn.execute(
        "INSERT INTO events (id, name, event_date, last_edited, location) VALUES ('e1', 'Camp', '2026/07/01', 'now', 'Site A')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO event_tabs (id, event_id, tab_type, label, position, settings) VALUES ('t_sched', 'e1', 'schedule', 'Schedule', 0, '{}')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO event_tabs (id, event_id, tab_type, label, position, settings) VALUES ('t_part', 'e1', 'participant', 'Participants', 1, '{}')",
        [],
    ).unwrap();

    // Insert activity, group, participant referencing event tabs
    conn.execute(
        "INSERT INTO activities (id, event_tab_id, title, day_date, start_time, end_time, color) VALUES ('a1', 't_sched', 'Intro', '2026-07-01', '09:00', '10:00', 'blue')",
        [],
    ).unwrap();

    conn.execute(
        "INSERT INTO groups (id, event_tab_id, name, position) VALUES ('g1', 't_part', 'Group 1', 0)",
        [],
    ).unwrap();

    conn.execute(
        "INSERT INTO participants (id, event_tab_id, group_id, name, role) VALUES ('p1', 't_part', 'g1', 'Alice', 'leader')",
        [],
    ).unwrap();

    // Deleting the event must cascade delete all associated records
    conn.execute("DELETE FROM events WHERE id = 'e1'", []).unwrap();

    let tab_count: i64 = conn.query_row("SELECT count(*) FROM event_tabs WHERE event_id = 'e1'", [], |r| r.get(0)).unwrap();
    let act_count: i64 = conn.query_row("SELECT count(*) FROM activities WHERE event_tab_id = 't_sched'", [], |r| r.get(0)).unwrap();
    let grp_count: i64 = conn.query_row("SELECT count(*) FROM groups WHERE event_tab_id = 't_part'", [], |r| r.get(0)).unwrap();
    let part_count: i64 = conn.query_row("SELECT count(*) FROM participants WHERE event_tab_id = 't_part'", [], |r| r.get(0)).unwrap();

    assert_eq!(tab_count, 0);
    assert_eq!(act_count, 0);
    assert_eq!(grp_count, 0);
    assert_eq!(part_count, 0);
}

#[test]
fn test_group_delete_sets_participant_group_id_null() {
    let conn = setup_test_db();

    conn.execute(
        "INSERT INTO events (id, name, event_date, last_edited, location) VALUES ('e1', 'Camp', '2026/07/01', 'now', 'Site A')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO event_tabs (id, event_id, tab_type, label, position, settings) VALUES ('t_part', 'e1', 'participant', 'Participants', 0, '{}')",
        [],
    ).unwrap();

    conn.execute(
        "INSERT INTO groups (id, event_tab_id, name, position) VALUES ('g1', 't_part', 'Alpha', 0)",
        [],
    ).unwrap();

    conn.execute(
        "INSERT INTO participants (id, event_tab_id, group_id, name, role) VALUES ('p1', 't_part', 'g1', 'Bob', 'member')",
        [],
    ).unwrap();

    // Delete group 'g1'
    conn.execute("DELETE FROM groups WHERE id = 'g1'", []).unwrap();

    // Participant 'p1' should still exist, but group_id must be NULL
    let group_id: Option<String> = conn
        .query_row("SELECT group_id FROM participants WHERE id = 'p1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(group_id, None);
}

#[test]
fn test_participant_role_check_constraint() {
    let conn = setup_test_db();

    conn.execute(
        "INSERT INTO events (id, name, event_date, last_edited, location) VALUES ('e1', 'Summit', '2026/09/01', 'now', 'Room 1')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO event_tabs (id, event_id, tab_type, label, position, settings) VALUES ('t_part', 'e1', 'participant', 'Participants', 0, '{}')",
        [],
    ).unwrap();

    // Valid role 'leader' should succeed
    let res = conn.execute(
        "INSERT INTO participants (id, event_tab_id, name, role) VALUES ('p1', 't_part', 'Charlie', 'leader')",
        [],
    );
    assert!(res.is_ok());

    // Invalid role 'admin' should fail CHECK constraint
    let invalid_res = conn.execute(
        "INSERT INTO participants (id, event_tab_id, name, role) VALUES ('p2', 't_part', 'Dave', 'admin')",
        [],
    );
    assert!(invalid_res.is_err());
}
