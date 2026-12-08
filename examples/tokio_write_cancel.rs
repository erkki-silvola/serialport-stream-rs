//! Large write cancelled by a zero timeout, then exit (exercises write cancel on drop).
//!
//! Run:
//! ```text
//! cargo run --example tokio_write_cancel -- /dev/ttyUSB0 115200
//! cargo run --example tokio_write_cancel --features tracing -- /dev/ttyUSB0 115200 --size 4194304 --trace
//! ```

use std::time::{Duration, Instant};

use anyhow::Result;
use clap::{Arg, Command};
use serialport_stream::{new, AsyncWriteExt};

#[tokio::main]
async fn main() -> Result<()> {
    let matches = Command::new("Serialport write cancel example (Tokio)")
        .about("Start a very large write, drop it via a zero timeout, then exit")
        .disable_version_flag(true)
        .arg(
            Arg::new("port")
                .help("Device path (e.g. /dev/ttyUSB0 or COM3)")
                .use_value_delimiter(false)
                .required(true),
        )
        .arg(Arg::new("baud").use_value_delimiter(false).required(true))
        .arg(
            Arg::new("size")
                .long("size")
                .help("Write payload size in bytes")
                .takes_value(true)
                .default_value("1048576"),
        )
        .arg(
            Arg::new("trace")
                .long("trace")
                .help("Enable tracing INFO logs to stdout")
                .takes_value(false),
        )
        .get_matches();

    let port_name = matches.value_of("port").unwrap();
    let baud_rate = matches.value_of("baud").unwrap().parse::<u32>()?;
    let size = matches.value_of("size").unwrap().parse::<usize>()?;

    if matches.is_present("trace") {
        let _ = tracing_subscriber::fmt()
            .with_writer(std::io::stdout)
            .with_max_level(tracing::Level::INFO)
            .with_target(false)
            .try_init();
        println!("Tracing enabled (INFO -> stdout)");
    }

    println!("Opening {} @ {} baud", port_name, baud_rate);
    let mut stream = new(port_name, baud_rate).dtr_on_open(true).open()?;

    let payload: Vec<u8> = (0..size).map(|i| i as u8).collect();
    println!("Writing {size} bytes with zero timeout");

    let start = Instant::now();
    match tokio::time::timeout(Duration::ZERO, stream.write_all(&payload)).await {
        Ok(Ok(())) => println!("write completed before timeout"),
        Ok(Err(e)) => eprintln!("write error: {e}"),
        Err(_) => println!("write timed out, future dropped"),
    }

    drop(stream);
    println!("stream dropped after {:?}, exiting", start.elapsed());

    Ok(())
}
