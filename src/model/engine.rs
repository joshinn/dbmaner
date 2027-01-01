//! Engine/JDBC URL helpers.

use super::*;

// ---------------------------------------------------------------------------
// Engine + JDBC helpers
// ---------------------------------------------------------------------------

pub(super) fn engine_label(type_key: &str, driver: &str, url: &str) -> (String, String) {
    let driver_lower = driver.to_ascii_lowercase();
    let url_lower = url.to_ascii_lowercase();
    let mut key = type_key.trim().to_ascii_uppercase();

    if key.is_empty() {
        if driver_lower.contains("mysql") || url_lower.contains("mysql") {
            key = "MYSQL".to_string();
        } else if driver_lower.contains("gbasedbt") || url_lower.contains("gbasedbt") {
            key = "GBASE".to_string();
        } else if driver_lower.contains("postgres") {
            key = "POSTGRESQL".to_string();
        } else if driver_lower.contains("oracle") {
            key = "ORACLE".to_string();
        } else if driver_lower.contains("sqlserver") || driver_lower.contains("mssql") {
            key = "SQLSERVER".to_string();
        } else if driver_lower.contains("sqlite") {
            key = "SQLITE".to_string();
        }
    }

    if key.is_empty() {
        return ("数据库".to_string(), "generic".to_string());
    }
    if key == "GBASE" {
        let label = if driver_lower.contains("gbasedbt") || url_lower.contains("gbasedbt") {
            "GBase 8s"
        } else {
            "GBase"
        };
        return (label.to_string(), "gbase".to_string());
    }
    if let Some(definition) = engine_definition_by_support(&key) {
        return (definition.label.to_string(), definition.key.to_string());
    }
    if driver_lower.contains("gbasedbt") || url_lower.contains("gbasedbt") {
        return ("GBase 8s".to_string(), "gbase".to_string());
    }
    let label = type_key.trim().to_string();
    let slug: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    (
        label,
        if slug.is_empty() {
            "generic".to_string()
        } else {
            slug
        },
    )
}

pub(super) struct ParsedJdbc {
    pub(super) host: String,
    pub(super) port: Option<u16>,
    pub(super) database: String,
}

pub(super) fn parse_jdbc_url(url: &str) -> ParsedJdbc {
    let trimmed_url = url.trim();
    let rest = trimmed_url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed_url);
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = parse_host_port(authority);
    let database = path
        .split(['?', ';', ':'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    ParsedJdbc {
        host,
        port,
        database,
    }
}

pub(super) fn parse_host_port(authority: &str) -> (String, Option<u16>) {
    let authority = authority
        .split(['?', ';'])
        .next()
        .unwrap_or(authority)
        .trim();
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let host = rest[..end].to_string();
            let port = rest[end + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok());
            return (host, port);
        }
    }
    if let Some((host, port_text)) = authority.rsplit_once(':') {
        if let Ok(port) = port_text.parse::<u16>() {
            return (host.to_string(), Some(port));
        }
    }
    (authority.to_string(), None)
}
