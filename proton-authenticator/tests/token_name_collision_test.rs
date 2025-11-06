// Test to reproduce token name collision bug
// Scenario: User imports tokens with different names, edits them to have the same name,
// and then notices some tokens disappear after syncing.

use proton_authenticator::{AuthenticatorEntry, operations::{LocalEntry, RemoteEntry, AuthenticatorEntryState, calculate_operations_to_perform}};

const URI_TEMPLATE: &str = "otpauth://totp/LABEL?secret=SECRET&issuer=ISSUER&algorithm=SHA256&digits=8&period=15";

fn create_entry_with_name_and_issuer(name: &str, issuer: &str, secret: &str) -> AuthenticatorEntry {
    let uri = URI_TEMPLATE
        .replace("LABEL", name)
        .replace("SECRET", secret)
        .replace("ISSUER", issuer);
    AuthenticatorEntry::from_uri(&uri, None).unwrap()
}

#[test]
fn test_two_entries_with_same_name_different_issuer() {
    // Simulate user importing two tokens:
    // Name: "Dashlane bob@example.com", Issuer: "Dashlane"
    // Name: "Digitalocean bob@example.com", Issuer: "Digitalocean"
    let entry1 = create_entry_with_name_and_issuer("Dashlane bob@example.com", "Dashlane", "SECRET1");
    let entry2 = create_entry_with_name_and_issuer("Digitalocean bob@example.com", "Digitalocean", "SECRET2");

    println!("Entry 1 ID: {}", entry1.id);
    println!("Entry 1 Name: {}", entry1.name());
    println!("Entry 1 Issuer: {}", entry1.issuer());

    println!("Entry 2 ID: {}", entry2.id);
    println!("Entry 2 Name: {}", entry2.name());
    println!("Entry 2 Issuer: {}", entry2.issuer());

    // Verify they have different IDs
    assert_ne!(entry1.id, entry2.id);
    assert_ne!(entry1.name(), entry2.name());
    assert_ne!(entry1.issuer(), entry2.issuer());
}

#[test]
fn test_two_entries_after_editing_to_same_name() {
    // Create two entries with different names initially
    let entry1 = create_entry_with_name_and_issuer("Dashlane bob@example.com", "Dashlane", "SECRET1");
    let entry2 = create_entry_with_name_and_issuer("Digitalocean bob@example.com", "Digitalocean", "SECRET2");

    // Simulate user editing both names to be the same
    // Note: In reality, the user would call the update() method, but that creates a new entry content
    // For this test, we'll manually create entries that simulate the post-edit state
    let edited_entry1 = create_entry_with_name_and_issuer("bob@example.com", "Dashlane", "SECRET1");
    let edited_entry2 = create_entry_with_name_and_issuer("bob@example.com", "Digitalocean", "SECRET2");

    println!("\nAfter editing:");
    println!("Entry 1 ID: {}", edited_entry1.id);
    println!("Entry 1 Name: {}", edited_entry1.name());
    println!("Entry 1 Issuer: {}", edited_entry1.issuer());

    println!("Entry 2 ID: {}", edited_entry2.id);
    println!("Entry 2 Name: {}", edited_entry2.name());
    println!("Entry 2 Issuer: {}", edited_entry2.issuer());

    // Verify they still have different IDs
    assert_ne!(edited_entry1.id, edited_entry2.id);
    // Now they have the SAME name
    assert_eq!(edited_entry1.name(), edited_entry2.name());
    // But different issuers
    assert_ne!(edited_entry1.issuer(), edited_entry2.issuer());
}

#[test]
fn test_sync_with_colliding_names() {
    // This test simulates a sync operation where two local entries have the same name
    let entry1 = create_entry_with_name_and_issuer("bob@example.com", "Dashlane", "SECRET1");
    let entry2 = create_entry_with_name_and_issuer("bob@example.com", "Digitalocean", "SECRET2");

    let local_entry1 = LocalEntry {
        entry: entry1.clone(),
        state: AuthenticatorEntryState::Synced,
        modify_time: 1000,
        local_modify_time: None,
    };

    let local_entry2 = LocalEntry {
        entry: entry2.clone(),
        state: AuthenticatorEntryState::Synced,
        modify_time: 1000,
        local_modify_time: None,
    };

    // Calculate operations for sync - this should preserve both entries
    let operations = calculate_operations_to_perform(vec![], vec![local_entry1, local_entry2]);

    println!("\nSync operations count: {}", operations.len());
    for (idx, op) in operations.iter().enumerate() {
        println!("Operation {}: {:?}, Entry Name: {}, Entry Issuer: {}",
            idx, op.operation, op.entry.name(), op.entry.issuer());
    }

    // CRITICAL: Both entries should result in operations, not just one
    // If this fails, it means one entry was silently dropped due to name collision
    assert_eq!(operations.len(), 2, "Both entries should be preserved during sync");
}

#[test]
fn test_list_to_map_with_duplicate_keys_drops_entries() {
    // This test demonstrates the bug in list_to_map
    use proton_authenticator::utils::list_to_map;

    let entry1 = create_entry_with_name_and_issuer("bob@example.com", "Dashlane", "SECRET1");
    let entry2 = create_entry_with_name_and_issuer("bob@example.com", "Digitalocean", "SECRET2");

    // If we use name as the key (BUG), one entry will be dropped
    let map_by_name = list_to_map(vec![entry1.clone(), entry2.clone()], |e| e.name());
    println!("\nMap by name size: {}", map_by_name.len());
    assert_eq!(map_by_name.len(), 1, "list_to_map drops entries with duplicate keys!");

    // If we use ID as the key (CORRECT), both entries are preserved
    let map_by_id = list_to_map(vec![entry1.clone(), entry2.clone()], |e| e.id.clone());
    println!("Map by ID size: {}", map_by_id.len());
    assert_eq!(map_by_id.len(), 2, "Using ID as key preserves all entries");
}
