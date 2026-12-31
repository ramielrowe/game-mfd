//! A game that isn't there, at the address of the real one, to try the app without it.
//! It prints every action that it is told. The passphrase is `rehearsal`. It has made-up
//! prices too, for an app that `GAME_MFD_PRICES` sends here.
//!
//! ```sh
//! cargo run --release --example mock_game
//! ```
//!
//! Put that word into a settings file made for this, and name it in `GAME_MFD_SETTINGS`. The
//! app looks at that only in a rehearsal. `tools/session.sh` does all of it.

use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::ExitCode;
use std::time::Duration;
use std::{io, thread};

use sc_telemetry_mock::MockServer;
use sc_telemetry_proto::v1::{
    FrameHeader, TelemetryStreamResponse, VehicleFlight, VehicleFlightInstruments, VehicleFrame,
    VehicleState, WeaponsFrame, WeaponsSettings,
};

mod prices;
#[allow(dead_code)]
#[path = "../pictures/samples.rs"]
mod samples;

/// Where the app looks for the game.
const GAME: &str = "127.0.0.1:2942";

/// Where the prices are.
const PRICES: &str = "127.0.0.1:2943";

/// So often there is a frame, for so long.
const INTERVAL: Duration = Duration::from_millis(50);
const FRAMES: u64 = 20 * 60 * 60;

/// A ship with fuel enough for no warning. It stays as it is, so that a picture of it
/// doesn't depend on the time.
fn frame(sequence: u64) -> TelemetryStreamResponse {
    let instruments = VehicleFlightInstruments {
        hydrogen_fuel: 0.9,
        quantum_fuel: Some(0.8),
        ..Default::default()
    };
    let flight = VehicleFlight { instruments: Some(instruments), ..Default::default() };
    let state = VehicleState { flight: Some(flight), ..Default::default() };
    let settings = WeaponsSettings { gimbals_locked: true, ..Default::default() };
    TelemetryStreamResponse {
        header: Some(FrameHeader { sequence, ..Default::default() }),
        vehicle: Some(VehicleFrame { state: Some(state) }),
        weapons: Some(WeaponsFrame { settings: Some(settings), ..Default::default() }),
        ..Default::default()
    }
}

/// Passes on all that comes from `from`, until it ends.
fn pass_on(mut from: TcpStream, mut to: TcpStream) {
    thread::spawn(move || {
        let _ = io::copy(&mut from, &mut to);
        let _ = to.shutdown(Shutdown::Both);
    });
}

/// Connects an app to the mock at `mock`, which only listens on a port of its own choice.
fn connect(app: TcpStream, mock: &str) -> io::Result<()> {
    let mock = TcpStream::connect(mock)?;
    pass_on(app.try_clone()?, mock.try_clone()?);
    pass_on(mock, app);
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let listener = match TcpListener::bind(GAME) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("{GAME} can't be used, maybe because the game is running: {e}");
            return ExitCode::FAILURE;
        }
    };
    match TcpListener::bind(PRICES) {
        Ok(listener) => drop(thread::spawn(|| prices::serve(listener))),
        Err(e) => {
            eprintln!("{PRICES} can't be used: {e}");
            return ExitCode::FAILURE;
        }
    }
    let mock = MockServer::builder()
        .frames((1..FRAMES).map(frame))
        .interval(INTERVAL)
        .passphrase("rehearsal")
        .start()
        .await;
    let addr = mock.addr().to_string();
    thread::spawn(move || {
        for app in listener.incoming().flatten() {
            if let Err(e) = connect(app, &addr) {
                eprintln!("no connection to the mock: {e}");
            }
        }
    });
    eprintln!("The mock game is at {GAME}.");
    let mut printed = 0;
    loop {
        tokio::time::sleep(INTERVAL).await;
        let calls = mock.counters().trigger_calls;
        for call in &calls[printed..] {
            println!("{call}");
        }
        printed = calls.len();
    }
}
