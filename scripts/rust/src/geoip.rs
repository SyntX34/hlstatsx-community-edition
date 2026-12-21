use std::net::Ipv4Addr;

use sqlx::{MySqlPool, Row};

/*
 * GeoLiteCity lookup backed by the existing HLstatsX MySQL GeoIP tables.
 * Avoids pulling native MaxMind C dependencies on 32/64-bit Windows and Linux.
 */

#[derive(Debug, Clone, Default)]
pub struct GeoInfo {
    pub city: String,
    pub state: String,
    pub country: String,
    pub flag: String,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
}

pub async fn lookup_ip(pool: &MySqlPool, ip_str: &str) -> Option<GeoInfo> {
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    let ip_num = u32::from(ip) as i64;

    let row = sqlx::query(
        "SELECT l.city, l.region, l.country, l.countryCode, l.latitude, l.longitude \
         FROM geoLiteCity_Blocks b \
         INNER JOIN geoLiteCity_Location l ON l.locId = b.locId \
         WHERE ? BETWEEN b.startIpNum AND b.endIpNum LIMIT 1",
    )
    .bind(ip_num)
    .fetch_optional(pool)
    .await
    .ok()??;

    Some(GeoInfo {
        city: row.try_get("city").unwrap_or_default(),
        state: row.try_get("region").unwrap_or_default(),
        country: row.try_get("country").unwrap_or_default(),
        flag: row.try_get("countryCode").unwrap_or_default(),
        lat: row.try_get("latitude").ok(),
        lng: row.try_get("longitude").ok(),
    })
}
