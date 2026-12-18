//! C ABI over `maple_browse::query` and `maple_browse::arrange` (#6699): the
//! browse filter grammar and grid order every native host shares. Requests and answers are UTF-8 JSON; an answer is owned
//! by the host and freed once with [`maple_free_browse_query_json`].

use std::ffi::{c_char, CStr, CString};

use maple_browse::arrange::{arrange, ArrangeFacts, GroupBy, SortKey};
use maple_browse::query::{
    facet_counts, matches, parse, prepare, with_facet, Facet, Flag, Kind, PhotoFacts,
};
use serde_json::{json, Value};

use crate::error::set_last_error;

const RC_NULL_ARGUMENT: i32 = 1;
const RC_NOT_UTF8: i32 = 2;
const RC_BAD_REQUEST: i32 = 3;
const MAX_REQUEST_BYTES: usize = 64 * 1024 * 1024;

fn photo_from(value: &Value) -> PhotoFacts {
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_string();
    PhotoFacts {
        name: text("name"),
        stars: value["stars"].as_u64().unwrap_or(0).min(5) as u8,
        flag: match value["flag"].as_str() {
            Some("pick") => Flag::Pick,
            Some("reject") => Flag::Reject,
            _ => Flag::None,
        },
        label: value["label"]
            .as_str()
            .filter(|l| !l.is_empty())
            .map(str::to_lowercase),
        kind: match value["kind"].as_str() {
            Some("raw") => Kind::Raw,
            Some("pair") => Kind::Pair,
            Some("heic") => Kind::Heic,
            Some("jpeg") => Kind::Jpeg,
            _ => Kind::Other,
        },
        edited: value["edited"].as_bool().unwrap_or(false),
        camera: text("camera"),
        folder: text("folder"),
    }
}

/// Runs a query over a folder's photos. Request:
/// `{"query": "...", "photos": [{"name","stars","flag","label","kind","edited","camera","folder"}], "counts": true}`.
/// Answer: `{"matches": [bool per photo], "facets": {"rating": "3", ...} as written,
/// "text": ["word"], "counts": {"rating": [{"value": "any", "count": 5}, ...], ...}}`;
/// `counts` is empty unless asked for.
pub fn run_query(request: &Value) -> Result<Value, String> {
    let query_text = request["query"].as_str().unwrap_or_default();
    let photos: Vec<PhotoFacts> = request["photos"]
        .as_array()
        .ok_or("photos must be an array")?
        .iter()
        .map(photo_from)
        .collect();
    let query = parse(query_text);
    let prepared = prepare(&photos);
    let matched: Vec<bool> = prepared.iter().map(|p| matches(&query, p, None)).collect();
    let facets: serde_json::Map<String, Value> = query
        .written
        .iter()
        .map(|(f, v)| (f.key().to_string(), json!(v)))
        .collect();
    let wants_counts = request["counts"].as_bool().unwrap_or(false);
    let counts: serde_json::Map<String, Value> = Facet::ALL
        .into_iter()
        .filter(|_| wants_counts)
        .map(|f| {
            let rows: Vec<Value> = facet_counts(&query, &prepared, f)
                .into_iter()
                .map(|(value, count)| json!({ "value": value, "count": count }))
                .collect();
            (f.key().to_string(), Value::Array(rows))
        })
        .collect();
    Ok(json!({ "matches": matched, "facets": facets, "text": query.text, "counts": counts }))
}

unsafe fn write_out(out: *mut *mut c_char, text: String) -> i32 {
    match CString::new(text) {
        Ok(owned) => {
            *out = owned.into_raw();
            0
        }
        Err(_) => {
            set_last_error("answer holds a NUL byte".into());
            RC_BAD_REQUEST
        }
    }
}

/// Runs [`run_query`] on `request_json` (`length` bytes of UTF-8). On success
/// `out_json` holds the answer; free it with [`maple_free_browse_query_json`].
#[no_mangle]
pub unsafe extern "C" fn maple_browse_query_run(
    request_json: *const u8,
    length: usize,
    out_json: *mut *mut c_char,
) -> i32 {
    respond(
        "maple_browse_query_run",
        request_json,
        length,
        out_json,
        run_query,
    )
}

fn arrange_facts_from(value: &Value) -> ArrangeFacts {
    ArrangeFacts {
        name: value["name"].as_str().unwrap_or_default().to_string(),
        captured: value["captured"].as_i64(),
        day: value["day"].as_str().unwrap_or_default().to_string(),
        stars: value["stars"].as_u64().unwrap_or(0).min(5) as u8,
        bytes: value["bytes"].as_u64().unwrap_or(0),
        changed: value["changed"].as_i64(),
        camera: value["camera"].as_str().unwrap_or_default().to_string(),
        pick: value["pick"].as_bool().unwrap_or(false),
    }
}

/// Request: `{"sort": "captured"|"name"|"rating"|"size"|"changed",
/// "ascending": true, "group": "day"|"camera"|"nothing", "photos":
/// [{"name","captured","day","stars","bytes","changed","camera","pick"}]}`.
/// Answer: `{"order": [index...], "groups": [{"key","start","count","picks"}]}`.
pub fn run_arrange(request: &Value) -> Result<Value, String> {
    let sort = request["sort"]
        .as_str()
        .and_then(SortKey::from_key)
        .ok_or("unknown sort")?;
    let group = request["group"]
        .as_str()
        .and_then(GroupBy::from_key)
        .ok_or("unknown group")?;
    let photos: Vec<ArrangeFacts> = request["photos"]
        .as_array()
        .ok_or("photos must be an array")?
        .iter()
        .map(arrange_facts_from)
        .collect();
    let ascending = request["ascending"].as_bool().unwrap_or(true);
    let arranged = arrange(&photos, sort, ascending, group);
    let groups: Vec<Value> = arranged
        .groups
        .iter()
        .map(|g| json!({ "key": g.key, "start": g.start, "count": g.count, "picks": g.picks }))
        .collect();
    Ok(json!({ "order": arranged.order, "groups": groups }))
}

/// Orders a folder's photos and folds them into groups; see [`run_arrange`]
/// for the JSON. Same return codes and ownership as [`maple_browse_query_run`].
///
/// # Safety
/// `request_json` must point to `length` readable bytes and `out_json` to a
/// writable pointer.
#[no_mangle]
pub unsafe extern "C" fn maple_browse_arrange(
    request_json: *const u8,
    length: usize,
    out_json: *mut *mut c_char,
) -> i32 {
    respond(
        "maple_browse_arrange",
        request_json,
        length,
        out_json,
        run_arrange,
    )
}

unsafe fn respond(
    name: &'static str,
    request_json: *const u8,
    length: usize,
    out_json: *mut *mut c_char,
    handle: fn(&Value) -> Result<Value, String>,
) -> i32 {
    crate::error::catch_panic_rc(name, || {
        if out_json.is_null() || request_json.is_null() || length > MAX_REQUEST_BYTES {
            return RC_NULL_ARGUMENT;
        }
        *out_json = std::ptr::null_mut();
        let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(request_json, length)) else {
            return RC_NOT_UTF8;
        };
        let answer = serde_json::from_str::<Value>(text)
            .map_err(|e| e.to_string())
            .and_then(|request| handle(&request));
        match answer {
            Ok(value) => write_out(out_json, value.to_string()),
            Err(error) => {
                set_last_error(error);
                RC_BAD_REQUEST
            }
        }
    })
}

/// The query string with the facet named `key` set to `value`, or cleared
/// when `value` is null or empty. An unknown key leaves the query as it was.
/// Free `out_query` with [`maple_free_browse_query_json`].
#[no_mangle]
pub unsafe extern "C" fn maple_browse_query_set(
    query: *const c_char,
    key: *const c_char,
    value: *const c_char,
    out_query: *mut *mut c_char,
) -> i32 {
    crate::error::catch_panic_rc("maple_browse_query_set", || {
        if out_query.is_null() || query.is_null() || key.is_null() {
            return RC_NULL_ARGUMENT;
        }
        *out_query = std::ptr::null_mut();
        let value = (!value.is_null()).then(|| CStr::from_ptr(value).to_str());
        let (Ok(query), Ok(key), Ok(value)) = (
            CStr::from_ptr(query).to_str(),
            CStr::from_ptr(key).to_str(),
            value.transpose(),
        ) else {
            return RC_NOT_UTF8;
        };
        let updated =
            Facet::from_key(key).map_or_else(|| query.to_string(), |f| with_facet(query, f, value));
        write_out(out_query, updated)
    })
}

/// Frees a string returned by the `maple_browse_query_*` calls. Null is a no-op.
#[no_mangle]
pub unsafe extern "C" fn maple_free_browse_query_json(json: *mut c_char) {
    crate::error::catch_panic("maple_free_browse_query_json", (), || {
        if !json.is_null() {
            drop(CString::from_raw(json));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrange_answers_order_and_groups() {
        let request = json!({
            "sort": "captured", "ascending": false, "group": "day",
            "photos": [
                {"name": "A.RAF", "captured": 10, "day": "2026-03-07", "pick": true},
                {"name": "B.RAF", "captured": 30, "day": "2026-03-08"},
                {"name": "C.RAF", "captured": 20, "day": "2026-03-07"}
            ]
        });
        let answer = run_arrange(&request).unwrap();
        assert_eq!(answer["order"], json!([1, 2, 0]));
        assert_eq!(
            answer["groups"][1],
            json!({"key": "2026-03-07", "start": 1, "count": 2, "picks": 1})
        );
        assert!(run_arrange(&json!({"sort": "colour", "group": "day", "photos": []})).is_err());
    }

    #[test]
    fn run_answers_matches_facets_and_counts() {
        let request = json!({
            "query": "rating:3 harbour",
            "counts": true,
            "photos": [
                {"name": "A.RAF", "stars": 4, "kind": "pair", "folder": "Harbour"},
                {"name": "B.RAF", "stars": 1, "kind": "raw", "folder": "Harbour"},
                {"name": "C.HEIC", "stars": 5, "kind": "heic", "folder": "Hills"}
            ]
        });
        let answer = run_query(&request).unwrap();
        assert_eq!(answer["matches"], json!([true, false, false]));
        assert_eq!(answer["facets"], json!({"rating": "3"}));
        assert_eq!(answer["text"], json!(["harbour"]));
        assert_eq!(
            answer["counts"]["rating"][0],
            json!({"value": "any", "count": 2})
        );
        assert_eq!(
            answer["counts"]["rating"][2],
            json!({"value": "1", "count": 2})
        );
        assert_eq!(
            answer["counts"]["kind"][1],
            json!({"value": "raw", "count": 1})
        );
    }

    #[test]
    fn set_round_trips_through_the_c_abi() {
        let query = CString::new("harbour color:red").unwrap();
        let key = CString::new("label").unwrap();
        let value = CString::new("green").unwrap();
        let mut out: *mut c_char = std::ptr::null_mut();
        let rc = unsafe {
            maple_browse_query_set(query.as_ptr(), key.as_ptr(), value.as_ptr(), &mut out)
        };
        assert_eq!(rc, 0);
        let text = unsafe { CStr::from_ptr(out) }.to_str().unwrap().to_string();
        unsafe { maple_free_browse_query_json(out) };
        assert_eq!(text, "harbour label:green");
    }

    #[test]
    fn a_bad_request_is_refused() {
        let body = b"{\"query\": \"x\"}";
        let mut out: *mut c_char = std::ptr::null_mut();
        let rc = unsafe { maple_browse_query_run(body.as_ptr(), body.len(), &mut out) };
        assert_eq!(rc, RC_BAD_REQUEST);
        assert!(out.is_null());
    }
}
