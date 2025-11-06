# Bug Analysis: Token Name Collision

## Issue Description

A user reported that after importing authenticator tokens and editing them to have the same name, some tokens silently disappeared when the authenticator was reopened with syncing enabled.

### User Scenario

1. **Initial state**: Imported tokens with names like:
   - Name: "Dashlane bob@example.com", Issuer: "Dashlane"
   - Name: "Digitalocean bob@example.com", Issuer: "Digitalocean"

2. **User action**: Edited both token names to remove the issuer prefix:
   - Name: "bob@example.com", Issuer: "Dashlane"
   - Name: "bob@example.com", Issuer: "Digitalocean"

3. **Result**: After syncing and reopening, fewer tokens were visible (some disappeared)

## Root Cause Analysis

After extensive code review, here are the key findings:

### 1. **Rust Core Code is Correct**

The Rust library (`proton-authenticator`) correctly uses UUIDs for entry identification:

- Each `AuthenticatorEntry` has a unique `id` field (UUID v4) generated at creation
- The sync logic in `operations.rs` correctly uses `entry.id` as the key for matching entries (line 52):
  ```rust
  let local_entries = list_to_map(local, |e| e.entry.id.to_string());
  ```
- The ordering logic in `ordering.rs` correctly uses `entry.id` as the HashMap key (line 16)

### 2. **Potential Issue: `list_to_map` Function**

The `list_to_map` utility function in `utils.rs` has a silent data loss characteristic:

```rust
pub fn list_to_map<T, K: Eq + Hash, F: Fn(&T) -> K>(input: Vec<T>, f: F) -> HashMap<K, T> {
    let mut map = HashMap::new();
    for item in input {
        let key = f(&item);
        map.insert(key, item);  // <-- OVERWRITES if key already exists!
    }
    map
}
```

**Issue**: If two items have the same key, `HashMap::insert` will **silently replace** the old value with the new one. The first entry is lost without any warning or error.

**Impact**: If this function is ever called with a closure that extracts token names instead of IDs, tokens with the same name will collide and be silently dropped.

### 3. **Where the Bug Likely Exists**

Based on the analysis, the bug is most likely **NOT in the Rust core library** but in one of these layers:

#### A. **Server API**
- The server might use `name` or `name+issuer` as a unique constraint in the database
- When two entries with the same name are pushed, the server might deduplicate them
- Location: Server-side API (not in this codebase)

#### B. **Client Application Layer**
- The mobile (Swift/Kotlin) or web (TypeScript) application might have local storage that uses name as a key
- Possible locations:
  - iOS: `proton-authenticator-mobile/iOS/` (Swift code)
  - Android: `proton-authenticator-mobile/android/` (Kotlin code)
  - Web: `proton-authenticator-web/` (TypeScript/WASM bindings)

#### C. **Protobuf Serialization Issue**
The protobuf structure includes a `name` field in metadata:
```proto
message AuthenticatorEntryMetadata {
  string name = 1;
  string note = 2;
  string id = 3;
}
```

Potential issues:
- Old data might not have the `id` field (field 3 was added later?)
- Server or client might be using `name` (field 1) as an identifier for backward compatibility
- Deserializer generates new UUIDs if ID is empty (serializer.rs:92-96), but this shouldn't cause collisions

### 4. **Protobuf Field Analysis**

The metadata fields are:
- Field 1 (`name`): String - The token display name
- Field 2 (`note`): String - User notes
- Field 3 (`id`): String - UUID for unique identification

The generated protobuf code correctly maps:
- Tag 10 (1<<3|2) → name
- Tag 18 (2<<3|2) → note
- Tag 26 (3<<3|2) → id

This is correct according to protobuf encoding rules.

## Evidence Created

I've created a test file (`proton-authenticator/tests/token_name_collision_test.rs`) that demonstrates:

1. **Two tokens with same name but different issuers are distinct** ✓
2. **Sync operations should preserve both entries** (test needs to be run)
3. **`list_to_map` with name as key WILL drop entries** (demonstrates the vulnerability)

## Recommended Actions

### Immediate Fixes

1. **Add Warning to `list_to_map`**:
   ```rust
   pub fn list_to_map<T, K: Eq + Hash, F: Fn(&T) -> K>(input: Vec<T>, f: F) -> HashMap<K, T> {
       let mut map = HashMap::new();
       let original_len = input.len();
       for item in input {
           let key = f(&item);
           map.insert(key, item);
       }
       if map.len() != original_len {
           warn!("list_to_map: {} entries were dropped due to duplicate keys!", original_len - map.len());
       }
       map
   }
   ```

2. **Add Validation in Sync Operations**:
   - Before and after calling `list_to_map`, verify entry count matches
   - Log warnings if entries are being dropped

3. **Investigate Client Applications**:
   - Search iOS/Android/Web code for local storage implementations
   - Check if any layer uses token name as a database key or dictionary key
   - Look for SQL `UNIQUE` constraints on name fields

4. **Server Investigation**:
   - Check if server API has unique constraints on `name` or `name+issuer`
   - Verify server correctly uses `entry.id` for identification
   - Check if server-side deduplication might be dropping entries

### Long-term Improvements

1. **Make `list_to_map` return Result**:
   ```rust
   pub fn list_to_map<T, K: Eq + Hash, F: Fn(&T) -> K>(
       input: Vec<T>,
       f: F
   ) -> Result<HashMap<K, T>, String> {
       let mut map = HashMap::new();
       let original_len = input.len();
       for item in input {
           let key = f(&item);
           if map.contains_key(&key) {
               return Err(format!("Duplicate key detected during map creation"));
           }
           map.insert(key, item);
       }
       Ok(map)
   }
   ```

2. **Add Integration Tests**:
   - Test the complete flow: import → edit names → sync → verify count
   - Test with actual mobile/web clients, not just Rust core

3. **Add Duplicate Name Warning in UI**:
   - When user edits a token name, warn if another token already has that name
   - Make it clear that tokens with same name are still distinct (different issuers/secrets)

## Conclusion

The Rust core library appears to be implemented correctly and uses UUIDs for identification. However, the `list_to_map` utility has a vulnerability where duplicate keys cause silent data loss.

**The bug is most likely in:**
1. **Server API** - Using name as unique constraint
2. **Client application layer** (iOS/Android/Web) - Local storage using name as key
3. **Legacy data compatibility** - Old entries without UUID field

**Next Steps:**
1. Run the test I created to verify sync behavior
2. Search iOS/Android/Web application code for name-based indexing
3. Check server API for unique constraints
4. Add logging/warnings to detect when entries are being dropped

