//! C ABI over `maple_browse::query` (#6699): the browse filter grammar every
//! native host shares. Requests and answers are UTF-8 JSON; an answer is owned
//! by the host and freed once with [`maple_free_browse_query_json`].

use std::ffi::{c_char, CStr, CString};

use maple_browse::query::{
    facet_counts, matches, parse, with_facet, Facet, Flag, Kind, PhotoFacts,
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
        lens: text("lens"),
        folder: text("folder"),
    }
}

/// Runs a query over a folder's photos. Request:
/// `{"query": "...", "photos": [{"name","stars","flag","label","kind","edited","camera","lens","folder"}], "counts": true}`.
/// Answer: `{"matches": [bool per photo], "facets": {"rating": "3", ...},
/// "text": ["word"], "counts": {"rating": [{"value": "any", "count": 5}, ...], ...}}`;
/// `counts` is present only when asked for.
pub fn run_query(request: &Value) -> Result<Value, String> {
    let query_text = request["query"].as_str().unwrap_or_default();
    let photos: Vec<PhotoFacts> = request["photos"]
        .as_array()
        .ok_or("photos must be an array")?
        .iter()
        .map(photo_from)
        .collect();
    let query = parse(query_text);
    let matched: Vec<bool> = photos.iter().map(|p| matches(&query, p, None)).collect();
    let facets: serde_json::Map<String, Value> = query
        .facets
        .iter()
        .map(|(f, v)| (f.key().to_string(), json!(v)))
        .collect();
    let counts = request["counts"].as_bool().unwrap_or(false).then(|| {
        Facet::ALL
            .into_iter()
            .map(|f| {
                let counts: Vec<Value> = facet_counts(&query, &photos, f)
                    .into_iter()
                    .map(|(value, count)| json!({ "value": value, "count": count }))
                    .collect();
                (f.key().to_string(), Value::Array(counts))
            })
            .collect::<serde_json::Map<String, Value>>()
    });
    let answer = json!({ "matches": matched, "facets": facets, "text": query.text });
    Ok(match counts {
        Some(counts) => {
            let mut with_counts = answer;
            with_counts["counts"] = Value::Object(counts);
            with_counts
        }
        None => answer,
    })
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
    crate::error::catch_panic_rc("maple_browse_query_run", || {
        if out_json.is_null() || request_json.is_null() || length > MAX_REQUEST_BYTES {
            return RC_NULL_ARGUMENT;
        }
        *out_json = std::ptr::null_mut();
        let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(request_json, length)) else {
            return RC_NOT_UTF8;
        };
        let answer = serde_json::from_str::<Value>(text)
            .map_err(|e| e.to_string())
            .and_then(|request| run_query(&request));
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
