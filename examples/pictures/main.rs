//! Makes a picture of the pages, with a sample ship and sample prices. It is for
//! checking that a change leaves the pages as they were, and for the guides.
//!
//! ```sh
//! cargo run --release --example pictures -- <design> <folder> [name ...]
//!     [--compare <folder>] [--allow <pixels>]
//! ```
//!
//! `<design>` is `classic`, `modern` or `futuristic`, and its scenes are in the file of
//! that name here. `classic-bevy` has the scenes of Classic as the app still draws them,
//! and `odd-bevy` and `odd` have other states of it, drawn the two ways. Those with Bevy
//! need a graphics card, or a software one.
//!
//! Each picture is 768 x 768 pixels. `--compare` looks for the picture of the same
//! name in another folder, prints how many pixels differ, and writes them to
//! `<name>.diff.png`. The program ends with an error if any picture differs by more
//! than `--allow`, which is 0 if left out, or has nothing to be compared with.
//!
//! It never talks to the game, to an MFD or to UEX.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use game_mfd::canvas::{Picture, paint};

mod classic;
mod classic_bevy;
mod futuristic;
mod modern;
mod odd;
mod samples;
// Not every design needs all of it.
#[allow(dead_code)]
mod stand;

/// Width and height of a picture.
pub const SIZE: usize = 768;

/// A finished picture: red, green and blue for each pixel, row by row.
pub struct Shot {
    pub name: &'static str,
    pub pixels: Vec<u8>,
}

/// The pixels of a picture that a design has drawn.
pub fn painted(name: &'static str, picture: &Picture) -> Shot {
    let pixels = paint(picture, 1.0);
    let pixels = pixels.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    Shot { name, pixels }
}

struct Options {
    design: String,
    folder: PathBuf,
    /// The pictures to make. All of them if empty.
    names: Vec<String>,
    compare: Option<PathBuf>,
    allow: usize,
}

const USAGE: &str =
    "pictures classic|modern|futuristic <folder> [name ...] [--compare <folder>] [--allow <pixels>]";

impl Options {
    fn read(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let (mut plain, mut compare, mut allow) = (Vec::new(), None, 0);
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            match arg.as_str() {
                "--compare" => compare = Some(PathBuf::from(value()?)),
                "--allow" => allow = value()?.parse().map_err(|e| format!("--allow: {e}"))?,
                option if option.starts_with("--") => return Err(format!("{option} is unknown")),
                _ => plain.push(arg),
            }
        }
        let mut plain = plain.into_iter();
        let design = plain.next().ok_or("which design?")?;
        let folder = plain.next().ok_or("which folder?")?.into();
        Ok(Self { design, folder, names: plain.collect(), compare, allow })
    }
}

fn main() -> ExitCode {
    let options = match Options::read(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match run(&options) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Makes the pictures. Returns whether all of them are as they should be.
fn run(options: &Options) -> Result<bool, String> {
    let wanted = |name: &str| options.names.is_empty() || options.names.iter().any(|n| n == name);
    let known = match options.design.as_str() {
        "classic" => classic::names(),
        "classic-bevy" => classic_bevy::names(),
        "odd" | "odd-bevy" => Vec::new(),
        "modern" => modern::names(),
        "futuristic" => futuristic::names(),
        other => return Err(format!("no design is called {other}")),
    };
    if let Some(unknown) = options.names.iter().find(|name| !known.contains(&name.as_str())) {
        return Err(format!("no picture is called {unknown}. There are: {}", known.join(" ")));
    }
    let folder = &options.folder;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let shots = match options.design.as_str() {
        "modern" => modern::shots(wanted),
        "futuristic" => futuristic::shots(wanted),
        "classic-bevy" => classic_bevy::shots(wanted),
        "odd-bevy" => classic_bevy::odd_shots(),
        "odd" => {
            let shot = |i| {
                let (stand, colours) = odd::stand(i, std::time::Duration::from_secs(60) + odd::beat(i));
                painted(odd::name(i), &game_mfd::classic::draw(&stand.seen(), &colours))
            };
            (0..odd::COUNT).map(shot).collect()
        }
        _ => classic::shots(wanted),
    };

    let mut fine = true;
    for shot in &shots {
        write(&folder.join(format!("{}.png", shot.name)), &shot.pixels)?;
        let Some(before) = &options.compare else { continue };
        let before = match read(&before.join(format!("{}.png", shot.name))) {
            Ok(before) => before,
            Err(e) => {
                println!("{:24} nothing to compare with: {e}", shot.name);
                fine = false;
                continue;
            }
        };
        let (count, picture) = differences(&before, &shot.pixels);
        println!("{:24} {count} pixels differ", shot.name);
        let file = folder.join(format!("{}.diff.png", shot.name));
        if count > 0 {
            write(&file, &picture)?;
        } else {
            // One of an earlier run would be misleading.
            let _ = std::fs::remove_file(file);
        }
        fine &= count <= options.allow;
    }
    println!("{} pictures in {}", shots.len(), folder.display());
    Ok(fine)
}

/// How many pixels differ, and a picture of them: white on a dim copy of `after`.
fn differences(before: &[u8], after: &[u8]) -> (usize, Vec<u8>) {
    let mut count = 0;
    let pixels = before.chunks_exact(3).zip(after.chunks_exact(3)).flat_map(|(before, after)| {
        if before == after {
            return [0, 1, 2].map(|i| after[i] / 4);
        }
        count += 1;
        [255; 3]
    });
    let pixels = pixels.collect();
    (count, pixels)
}

fn write(file: &Path, pixels: &[u8]) -> Result<(), String> {
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        let size = SIZE as u32;
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(file)?), size, size);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?.write_image_data(pixels)?;
        Ok(())
    };
    write().map_err(|e| format!("{}: {e}", file.display()))
}

/// Reads a picture of the right size, with or without transparency.
fn read(file: &Path) -> Result<Vec<u8>, String> {
    let read = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut decoder = png::Decoder::new(BufReader::new(File::open(file)?));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let mut data = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut data)?;
        if (info.width as usize, info.height as usize) != (SIZE, SIZE) {
            return Err(format!("{} x {} pixels", info.width, info.height).into());
        }
        data.truncate(info.buffer_size());
        let samples = info.color_type.samples();
        if samples < 3 {
            return Err("a picture without colours".into());
        }
        Ok(data.chunks_exact(samples).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect())
    };
    read().map_err(|e| format!("{}: {e}", file.display()))
}
