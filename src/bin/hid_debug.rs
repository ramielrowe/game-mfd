//! Interactive HID input debugger.
//!
//! Lists HID devices (filtered to the WinWing vendor 0x4098 by default), lets
//! you pick one, and streams that device's input reports with byte- and
//! bit-level diff highlighting. Used to reverse-engineer which HID report
//! bytes/bits correspond to which physical bezel buttons.
//!
//! Usage:
//!   cargo run --bin hid_debug                  # WinWing devices only (vendor 0x4098)
//!   cargo run --bin hid_debug -- --all         # every HID device
//!   cargo run --bin hid_debug -- 0x044F        # filter to vendor 0x044F (Thrustmaster)
//!   cargo run --bin hid_debug -- 1234          # decimal vendor id
//!   cargo run --bin hid_debug -- --no-calibrate    # skip noise calibration
//!   cargo run --bin hid_debug -- --cal-secs=5      # longer noise calibration
//!   cargo run --bin hid_debug -- --only-id=0x01    # show only report id 0x01
//!   cargo run --bin hid_debug -- --skip-id=0x02    # ignore report id 0x02 (repeatable)
//!
//! The first byte of each report is treated as the HID **report ID** (HID
//! devices with multiple input "collections" prefix each report with an id and
//! emit them on the same endpoint). The tool maintains a separate previous
//! report per id and only diffs reports of the same id against each other —
//! otherwise alternating reports look like every byte is constantly changing.
//!
//! The tool also calibrates a "noise floor" at startup: it observes the
//! device for a couple of seconds with you NOT touching anything, records
//! which bits flip during that window per report id (counters, encoder ticks,
//! etc.), and suppresses those bits from the transition output during normal
//! capture. The full hex dump still shows every byte; only the per-bit
//! summary is filtered.

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::time::Instant;

use hidapi::{DeviceInfo, HidApi};

const WINWING_VENDOR: u16 = 0x4098;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show_all = args.iter().any(|a| a == "--all");
    let no_calibrate = args.iter().any(|a| a == "--no-calibrate");
    let cal_secs: f32 = args
        .iter()
        .find_map(|a| a.strip_prefix("--cal-secs="))
        .and_then(|s| s.parse().ok())
        .unwrap_or(2.5);
    let only_ids: Vec<u8> = args
        .iter()
        .filter_map(|a| a.strip_prefix("--only-id="))
        .filter_map(parse_u8)
        .collect();
    let skip_ids: Vec<u8> = args
        .iter()
        .filter_map(|a| a.strip_prefix("--skip-id="))
        .filter_map(parse_u8)
        .collect();
    let vendor_filter = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .and_then(|s| parse_u16(s));

    let api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("hidapi init failed: {e}");
            std::process::exit(1);
        }
    };

    let mut devices: Vec<&DeviceInfo> = api.device_list().collect();

    if !show_all {
        let v = vendor_filter.unwrap_or(WINWING_VENDOR);
        devices.retain(|d| d.vendor_id() == v);
        if devices.is_empty() {
            eprintln!(
                "No HID devices found with vendor 0x{:04X}. Use --all to list every device.",
                v
            );
            std::process::exit(1);
        }
    }

    // Sort for stable display order across runs.
    devices.sort_by_key(|d| {
        (
            d.vendor_id(),
            d.product_id(),
            d.usage_page(),
            d.usage(),
            d.path().to_string_lossy().to_string(),
        )
    });

    print_device_table(&devices);

    let choice = prompt_choice(devices.len());
    let info = devices[choice];

    println!();
    println!("Opening device #{choice}:");
    println!("  vendor       0x{:04X}", info.vendor_id());
    println!("  product      0x{:04X}", info.product_id());
    println!("  manufacturer {:?}", info.manufacturer_string().unwrap_or("?"));
    println!("  product_str  {:?}", info.product_string().unwrap_or("?"));
    println!("  serial       {:?}", info.serial_number().unwrap_or("?"));
    println!("  usage        0x{:04X}:0x{:04X}", info.usage_page(), info.usage());
    println!("  path         {}", info.path().to_string_lossy());
    println!();

    let device = match api.open_path(info.path()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Failed to open device: {e}");
            std::process::exit(1);
        }
    };

    let mut buf = [0u8; 128];

    // Per report-ID state: last seen report and noise mask. Byte 0 is the
    // report id, so each id has its own data layout.
    let mut prev_by_id: HashMap<u8, Vec<u8>> = HashMap::new();
    let mut noisy_by_id: HashMap<u8, Vec<[bool; 8]>> = HashMap::new();

    if !only_ids.is_empty() {
        println!("Filter: only showing report id(s) {}", format_ids(&only_ids));
    }
    if !skip_ids.is_empty() {
        println!("Filter: skipping report id(s) {}", format_ids(&skip_ids));
    }
    let id_allowed = move |id: u8| {
        if !only_ids.is_empty() {
            return only_ids.contains(&id);
        }
        !skip_ids.contains(&id)
    };

    if !no_calibrate {
        println!("Calibrating noise floor for {cal_secs:.1}s. DO NOT touch the device.");
        println!("Press Enter to start calibration...");
        let mut _line = String::new();
        let _ = io::stdin().lock().read_line(&mut _line);

        let cal_start = Instant::now();
        let mut cal_count: u64 = 0;
        let mut cal_prev_by_id: HashMap<u8, Vec<u8>> = HashMap::new();
        while cal_start.elapsed().as_secs_f32() < cal_secs {
            let n = match device.read_timeout(&mut buf, 200) {
                Ok(n) => n,
                Err(e) => {
                    eprintln!("device read error during calibration: {e}");
                    std::process::exit(1);
                }
            };
            if n == 0 {
                continue;
            }
            let report = &buf[..n];
            cal_count += 1;
            let id = report[0];
            if !id_allowed(id) {
                continue;
            }

            if let Some(prev) = cal_prev_by_id.get(&id) {
                if prev.len() == report.len() {
                    let noisy = noisy_by_id
                        .entry(id)
                        .or_insert_with(|| vec![[false; 8]; report.len()]);
                    while noisy.len() < report.len() {
                        noisy.push([false; 8]);
                    }
                    // Skip byte 0 (report id) — same by construction here.
                    for i in 1..report.len() {
                        let diff = prev[i] ^ report[i];
                        if diff == 0 {
                            continue;
                        }
                        for bit in 0..8 {
                            if diff & (1 << bit) != 0 {
                                noisy[i][bit] = true;
                            }
                        }
                    }
                }
            }
            cal_prev_by_id.insert(id, report.to_vec());
        }

        let mut ids: Vec<&u8> = cal_prev_by_id.keys().collect();
        ids.sort();
        println!("Calibration done: {cal_count} report(s) observed across {} report id(s):", ids.len());
        for id in ids {
            let baseline = cal_prev_by_id.get(id).unwrap();
            let n_noisy = noisy_by_id
                .get(id)
                .map(|bits| bits.iter().flatten().filter(|&&b| b).count())
                .unwrap_or(0);
            println!("  id=0x{:02X} ({} bytes) baseline={} noisy_bits={}",
                id, baseline.len(), hex_dump(baseline), n_noisy);
            if n_noisy > 0 {
                if let Some(bits) = noisy_by_id.get(id) {
                    let formatted: Vec<String> = bits.iter()
                        .enumerate()
                        .flat_map(|(i, bb)| {
                            bb.iter().enumerate().filter_map(move |(b, &n)| if n { Some(format!("byte={i}bit={b}")) } else { None })
                        })
                        .collect();
                    println!("    hidden: {}", formatted.join(", "));
                }
            }
        }
        println!("(Use --no-calibrate to disable, --cal-secs=N to lengthen.)");
        println!();
    }

    println!("Ready — press buttons on the device. Ctrl+C to exit.");
    println!("Each line either dumps a new report or lists bit transitions:");
    println!("  id=0xNN         (HID report id — buttons in different report ids are independent)");
    println!("  byte=N bit=B v  (button at byte=N bit=B went 0->1, i.e. pressed)");
    println!("  byte=N bit=B ^  (button at byte=N bit=B went 1->0, i.e. released)");
    println!("  encoded=X       (= byte*8 + bit; matches `slot_for_hid` in src/buttons.rs)");
    println!();

    let start = Instant::now();
    let mut report_count: u64 = 0;

    loop {
        let n = match device.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("device read error: {e}");
                std::process::exit(1);
            }
        };
        if n == 0 {
            continue;
        }
        let report = &buf[..n];
        let id = report[0];
        if !id_allowed(id) {
            continue;
        }
        report_count += 1;
        let t = start.elapsed().as_secs_f32();

        // Diff only against the previous report of the same id, and skip
        // byte 0 (the id byte itself) and any bits marked noisy in the
        // calibration phase for this id.
        let mut transitions: Vec<(usize, u8, bool, u8, u8)> = Vec::new();
        if let Some(prev) = prev_by_id.get(&id) {
            if prev.len() == report.len() {
                let noisy = noisy_by_id.get(&id);
                for byte_idx in 1..report.len() {
                    let p = prev[byte_idx];
                    let c = report[byte_idx];
                    if p == c {
                        continue;
                    }
                    let bit_diff = p ^ c;
                    for bit in 0..8u8 {
                        if bit_diff & (1 << bit) == 0 {
                            continue;
                        }
                        if noisy
                            .and_then(|bits| bits.get(byte_idx))
                            .map(|bits| bits[bit as usize])
                            .unwrap_or(false)
                        {
                            continue;
                        }
                        let pressed = c & (1 << bit) != 0;
                        transitions.push((byte_idx, bit, pressed, p, c));
                    }
                }
            }
        }

        // Print the hex dump on first-three reports (so user can see the
        // baseline for each id) or when there's an interesting change.
        let first_of_this_id = !prev_by_id.contains_key(&id);
        let interesting_change = !transitions.is_empty();
        if report_count <= 3 || first_of_this_id || interesting_change {
            println!(
                "[{:>8.3}s] #{report_count:<5} id=0x{:02X} ({}B):  {}",
                t,
                id,
                n,
                hex_dump(report)
            );
        }
        for (byte_idx, bit, pressed, p, c) in transitions {
            let marker = if pressed { "v PRESS  " } else { "^ RELEASE" };
            let encoded = byte_idx * 8 + bit as usize;
            println!(
                "             id=0x{:02X} byte={byte_idx:>3} bit={bit}  {marker}  encoded={encoded:<3} (prev=0x{p:02X} curr=0x{c:02X})",
                id
            );
        }
        prev_by_id.insert(id, report.to_vec());
    }
}

fn print_device_table(devices: &[&DeviceInfo]) {
    println!("Available HID devices:\n");
    println!(
        "{:>3}  {:>6} {:>6}  {:>9}  {:<30} {:<20} {}",
        "#", "VID", "PID", "USE", "Product", "Serial", "Path"
    );
    println!("{}", "-".repeat(120));
    for (i, d) in devices.iter().enumerate() {
        let product = d.product_string().unwrap_or("?");
        let serial = d.serial_number().unwrap_or("?");
        let path = d.path().to_string_lossy();
        println!(
            "{:>3}  0x{:04X} 0x{:04X}  {:04X}:{:04X}  {:<30} {:<20} {}",
            i,
            d.vendor_id(),
            d.product_id(),
            d.usage_page(),
            d.usage(),
            truncate(product, 30),
            truncate(&serial, 20),
            path,
        );
    }
    println!();
}

fn prompt_choice(count: usize) -> usize {
    loop {
        print!("Select device #: ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line).is_err() {
            std::process::exit(1);
        }
        let trimmed = line.trim();
        match trimmed.parse::<usize>() {
            Ok(n) if n < count => return n,
            _ => eprintln!("Enter a number between 0 and {}.", count - 1),
        }
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max - 1).collect();
        out.push('…');
        out
    }
}

fn hex_dump(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 3 + bytes.len() / 8);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && i % 8 == 0 {
            s.push(' ');
            s.push('|');
            s.push(' ');
        } else if i > 0 {
            s.push(' ');
        }
        s.push_str(&format!("{:02X}", b));
    }
    s
}

fn parse_u16(s: &str) -> Option<u16> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<u16>().ok()
    }
}

fn parse_u8(s: &str) -> Option<u8> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u8::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<u8>().ok()
    }
}

fn format_ids(ids: &[u8]) -> String {
    let parts: Vec<String> = ids.iter().map(|id| format!("0x{:02X}", id)).collect();
    parts.join(", ")
}
