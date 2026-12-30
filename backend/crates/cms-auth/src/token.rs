use axum::http::HeaderMap;
use axum::http::header::{AUTHORIZATION, COOKIE};
use cms_core::{CoreError, CoreResult};

/// Extracts a raw JWT from `Authorization: Bearer <token>` first, falling back
/// to the configured host cookie names in priority order.
///
/// Fails closed if an `Authorization` header is present with an invalid format.
pub(crate) fn extract_request_token(
    headers: &HeaderMap,
    cookie_names: &[String],
) -> CoreResult<Option<String>> {
    if let Some(bearer) = extract_bearer_token(headers)? {
        return Ok(Some(bearer.to_owned()));
    }

    Ok(extract_cookie_token(headers, cookie_names))
}

fn extract_bearer_token(headers: &HeaderMap) -> CoreResult<Option<&str>> {
    let Some(header_value) = headers.get(AUTHORIZATION) else {
        return Ok(None);
    };
    let raw = header_value
        .to_str()
        .map_err(|_| CoreError::Unauthorized("invalid Authorization header encoding".into()))?;

    let mut split = raw.splitn(2, ' ');
    let scheme = split.next().unwrap_or_default();
    let token = split.next().map(str::trim).unwrap_or_default();

    if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() {
        return Err(CoreError::Unauthorized(
            "Authorization header must use 'Bearer <token>' format".into(),
        ));
    }

    Ok(Some(token))
}

/// Parses `Cookie` headers at the byte level so an unrelated non-UTF-8 host
/// cookie never drops a valid JWT cookie in the same header.
fn extract_cookie_token(headers: &HeaderMap, cookie_names: &[String]) -> Option<String> {
    if cookie_names.is_empty() {
        return None;
    }

    let mut pairs: Vec<(&str, &str)> = Vec::new();
    for header_value in headers.get_all(COOKIE) {
        for segment in header_value.as_bytes().split(|b| *b == b';') {
            let Some(eq_idx) = segment.iter().position(|b| *b == b'=') else {
                continue;
            };
            let Ok(name_raw) = std::str::from_utf8(&segment[..eq_idx]) else {
                continue;
            };
            let Ok(val_raw) = std::str::from_utf8(&segment[eq_idx + 1..]) else {
                continue;
            };

            let name = name_raw.trim();
            let value = strip_optional_quotes(val_raw.trim());
            if !name.is_empty() && !value.is_empty() {
                pairs.push((name, value));
            }
        }
    }

    for wanted in cookie_names {
        let wanted = wanted.trim();
        if wanted.is_empty() {
            continue;
        }
        if let Some((_, val)) = pairs.iter().find(|(k, _)| *k == wanted) {
            return Some((*val).to_owned());
        }
    }

    None
}

fn strip_optional_quotes(value: &str) -> &str {
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};

    use super::*;

    fn cookies(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn prefers_bearer_header_over_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer header.jwt"));
        headers.insert(COOKIE, HeaderValue::from_static("access_token=cookie.jwt"));

        let token = extract_request_token(&headers, &cookies(&["access_token"])).unwrap();
        assert_eq!(token.as_deref(), Some("header.jwt"));
    }

    #[test]
    fn fails_closed_on_malformed_authorization_header_even_if_cookie_present() {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Basic abc123"));
        headers.insert(COOKIE, HeaderValue::from_static("access_token=cookie.jwt"));

        assert!(extract_request_token(&headers, &cookies(&["access_token"])).is_err());
    }

    #[test]
    fn extracts_exact_cookie_name_respecting_priority_and_quotes() {
        let mut headers = HeaderMap::new();
        headers.append(
            COOKIE,
            HeaderValue::from_static("other_access_token=wrong; access_token=\"tok.a.b\""),
        );
        headers.append(COOKIE, HeaderValue::from_static("cms_jwt=priority.jwt"));

        let token =
            extract_request_token(&headers, &cookies(&["cms_jwt", "access_token"])).unwrap();
        assert_eq!(token.as_deref(), Some("priority.jwt"));

        let fallback = extract_request_token(&headers, &cookies(&["access_token"])).unwrap();
        assert_eq!(fallback.as_deref(), Some("tok.a.b"));
    }

    #[test]
    fn ignores_unrelated_non_utf8_cookie_in_same_header() {
        let mut headers = HeaderMap::new();
        let raw =
            HeaderValue::from_bytes(b"legacy=\xff\xfe; access_token=valid.jwt.token").unwrap();
        headers.insert(COOKIE, raw);

        let token = extract_request_token(&headers, &cookies(&["access_token"])).unwrap();
        assert_eq!(token.as_deref(), Some("valid.jwt.token"));
    }

    #[test]
    fn treats_cleared_empty_cookie_as_absent() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("access_token=; theme=dark"),
        );

        let token = extract_request_token(&headers, &cookies(&["access_token"])).unwrap();
        assert_eq!(token, None);
    }
}
