//! Prices from a UEX that isn't there, at an address on this PC. They are the made-up ones
//! of the example `pictures`, in the form that UEX sends them.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

use serde_json::{Value, json};

use crate::samples;

/// An id for each name, by its place in the list.
fn id(names: &mut Vec<String>, name: &str) -> usize {
    let at = names.iter().position(|known| known == name).unwrap_or_else(|| {
        names.push(name.into());
        names.len() - 1
    });
    at + 1
}

/// The id of the ore that becomes the commodity with this id.
fn ore(refined: usize) -> usize {
    refined + 1_000
}

/// What UEX says to each question.
pub fn answers() -> Vec<(&'static str, Value)> {
    let (mut goods, mut places) = (Vec::new(), Vec::new());
    let (mut prices, mut terminals, mut commodities) = (Vec::new(), Vec::new(), Vec::new());
    for row in samples::prices().terminal_commodities {
        let (price, commodity) = (row.prices, row.commodity);
        let known = goods.len();
        let id_commodity = id(&mut goods, &commodity.name);
        if goods.len() > known {
            commodities.push(json!({
                "id": id_commodity,
                "name": commodity.name,
                "is_mineral": commodity.is_mineral,
                "is_refined": commodity.is_refined,
                "is_raw": commodity.is_raw,
                "is_harvestable": commodity.is_harvestable,
                "is_illegal": commodity.is_illegal,
                "is_buyable": commodity.is_buyable,
            }));
            if commodity.is_refined_ore {
                commodities.push(json!({
                    "id": ore(id_commodity),
                    "id_parent": id_commodity,
                    "name": format!("{} as it is mined", commodity.name),
                    "is_raw": 1,
                    "is_refinable": 1,
                }));
            }
        }
        let known = places.len();
        let id_terminal = id(&mut places, &price.terminal_name);
        if places.len() > known
            && let Some(terminal) = row.terminal
        {
            terminals.push(json!({
                "id": id_terminal,
                "name": terminal.name,
                "star_system_name": terminal.star_system_name,
                "planet_name": terminal.planet_name,
                "max_container_size": terminal.max_container_size,
            }));
        }
        prices.push(json!({
            "id_commodity": id_commodity,
            "id_terminal": id_terminal,
            "price_buy": price.price_buy,
            "price_sell": price.price_sell,
            "scu_buy": price.scu_buy,
            "scu_sell": price.scu_sell,
            "status_buy": price.status_buy,
            "status_sell": price.status_sell,
            "commodity_name": price.commodity_name,
            "terminal_name": price.terminal_name,
        }));
    }
    let bonus = |(refined, place, system, bonus): (&str, &str, &str, i64)| {
        json!({
            "id_commodity": ore(id(&mut goods, refined)),
            "terminal_name": format!("Refinement Center - {place}"),
            "star_system_name": system,
            "value": bonus,
        })
    };
    let yields: Vec<_> = samples::yields().map(bonus).collect();
    vec![
        ("commodities_prices_all", prices.into()),
        ("terminals", terminals.into()),
        ("commodities", commodities.into()),
        ("refineries_yields", yields.into()),
    ]
}

/// Answers all who ask, one after the other.
pub fn serve(listener: TcpListener) {
    let answers = answers();
    for app in listener.incoming().flatten() {
        if let Err(e) = answer(app, &answers) {
            eprintln!("no prices for the app: {e}");
        }
    }
}

fn answer(mut app: TcpStream, answers: &[(&str, Value)]) -> io::Result<()> {
    let mut lines = BufReader::new(app.try_clone()?).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    // The rest of the question ends with an empty line.
    while lines.next().transpose()?.is_some_and(|line| !line.is_empty()) {}
    let name = request.split('/').nth(1).unwrap_or_default();
    let (code, body) = match answers.iter().find(|(known, _)| *known == name) {
        Some((_, rows)) => (200, json!({ "status": "ok", "data": rows })),
        None => (404, json!({ "status": "nobody knows this" })),
    };
    let body = body.to_string();
    let length = body.len();
    write!(
        app,
        "HTTP/1.1 {code} X\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}"
    )
}
