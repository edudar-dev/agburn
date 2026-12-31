use super::{Connection, PathBuf, Timestamp};
use chrono::{DateTime, Utc};

/// IDE and host-managed conversations have different trajectory sources.
/// Use the recorded start rather than the database's filesystem birth time.
pub(super) fn read(db: &Connection) -> Option<(Timestamp, PathBuf)> {
    const CLI: i64 = 17;
    // The legacy parent reader concatenates columns, including the row ID.
    let blob: Vec<u8> = db
        .query_row(
            "SELECT data FROM trajectory_metadata_blob WHERE
         (SELECT source FROM trajectory_meta LIMIT 1) = ?1 LIMIT 1",
            [CLI],
            |row| row.get(0),
        )
        .ok()?;
    let mut fields = blob.as_slice();
    let mut start = None;
    let mut folder = None;
    while !fields.is_empty() {
        match field(&mut fields)? {
            (2, Some(bytes)) => start = timestamp(bytes),
            // Later workspaces can include a repository containing the first.
            (7, Some(uri)) if folder.is_none() => folder = Some(super::super::file_uri(uri)?),
            _ => {}
        }
    }
    Some((start?, folder?))
}

fn timestamp(mut bytes: &[u8]) -> Option<Timestamp> {
    let mut seconds = None;
    let mut nanos = 0;
    while !bytes.is_empty() {
        match varint(&mut bytes)? {
            8 => seconds = Some(i64::try_from(varint(&mut bytes)?).ok()?),
            16 => nanos = u32::try_from(varint(&mut bytes)?).ok()?,
            _ => return None,
        }
    }
    if nanos >= 1_000_000_000 {
        return None;
    }
    Some(DateTime::<Utc>::from_timestamp(seconds?, nanos)?.fixed_offset())
}

// Walk protobuf fields by their declared lengths so a nested URI or a
// timestamp in a payload cannot masquerade as a session start.
pub(super) fn field<'a>(bytes: &mut &'a [u8]) -> Option<(u64, Option<&'a [u8]>)> {
    let tag = varint(bytes)?;
    let length = match tag & 7 {
        0 => {
            varint(bytes)?;
            0
        }
        1 => 8,
        2 => usize::try_from(varint(bytes)?).ok()?,
        5 => 4,
        _ => return None,
    };
    let (value, rest) = bytes.split_at_checked(length)?;
    *bytes = rest;
    Some((tag >> 3, (tag & 7 == 2).then_some(value)))
}

pub(super) fn value(mut bytes: &[u8], tag: u64) -> Option<&[u8]> {
    let mut found = None;
    while !bytes.is_empty() {
        let (key, data) = field(&mut bytes)?;
        if key == tag {
            if found.is_some() {
                return None;
            }
            found = data;
        }
    }
    found
}

fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        if shift == 63 && byte > 1 {
            return None;
        }
        value |= u64::from(byte & 127) << shift;
        if byte < 128 {
            return Some(value);
        }
    }
    None
}
