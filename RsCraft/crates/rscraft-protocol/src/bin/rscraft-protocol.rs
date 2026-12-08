//! Small 1.8.9 protocol exerciser.
//!
//! ```text
//! rscraft-protocol status [host] [port]
//! rscraft-protocol join   [host] [port] [username] [seconds]
//! ```
//!
//! `status` performs the server-list exchange. `join` logs in to an
//! **offline-mode** server, answers keep-alives, replies to the initial
//! position/look teleport and prints the first chunks, block changes and chat
//! it sees. It never stores or renders anything.

use std::env;
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use rscraft_protocol::{ClientboundPlay, Connection, ProtocolError, login_offline, status_ping};

const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: u16 = 25565;
const DEFAULT_USERNAME: &str = "RsCraft";
const DEFAULT_JOIN_SECONDS: u64 = 20;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let mut args = env::args().skip(1);
    let command = match args.next() {
        Some(command) => command,
        None => {
            usage();
            return Ok(ExitCode::FAILURE);
        }
    };

    match command.as_str() {
        "status" | "ping" => run_status(args),
        "join" | "login" => run_join(args),
        "help" | "--help" | "-h" => {
            usage();
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command {other:?}; try `help`")),
    }
}

fn usage() {
    println!(
        "Usage:\n  \
         rscraft-protocol status [host] [port]\n  \
         rscraft-protocol join   [host] [port] [username] [seconds]\n\n\
         Defaults: host {DEFAULT_HOST}, port {DEFAULT_PORT}, username {DEFAULT_USERNAME}, \
         join duration {DEFAULT_JOIN_SECONDS}s.\n\
         `join` only works with offline-mode servers."
    );
}

fn run_status(mut args: impl Iterator<Item = String>) -> Result<ExitCode, String> {
    let host = args.next().unwrap_or_else(|| DEFAULT_HOST.to_owned());
    let port = parse_port(args.next())?;
    let mut stream = connect(&host, port)?;
    match status_ping(&mut stream, &host, port) {
        Ok(ping) => {
            println!("{}", ping.json);
            println!("latency: {:.1} ms", ping.latency.as_secs_f64() * 1000.0);
            Ok(ExitCode::SUCCESS)
        }
        Err(err) => Err(format!("status ping failed: {err}")),
    }
}

fn run_join(args: impl Iterator<Item = String>) -> Result<ExitCode, String> {
    let mut args = args;
    let host = args.next().unwrap_or_else(|| DEFAULT_HOST.to_owned());
    let port = parse_port(args.next())?;
    let username = args.next().unwrap_or_else(|| DEFAULT_USERNAME.to_owned());
    let seconds = match args.next() {
        Some(value) => value
            .parse::<u64>()
            .map_err(|_| format!("invalid join duration {value:?}"))?,
        None => DEFAULT_JOIN_SECONDS,
    };

    let stream = connect(&host, port)?;
    // A read timeout keeps the join loop finite when the server goes quiet.
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|err| format!("cannot set read timeout: {err}"))?;
    let mut connection = Connection::new(stream);

    let success = login_offline(&mut connection, &host, port, &username)
        .map_err(|err| format!("login failed: {err}"))?;
    println!("logged in as {} ({})", success.username, success.uuid);

    let deadline = Instant::now() + Duration::from_secs(seconds);
    // Join Game is always the first play packet; default to Overworld sky light
    // until it arrives.
    let mut has_sky_light = true;
    let mut chunks = 0usize;
    let mut skipped = 0usize;

    loop {
        if Instant::now() >= deadline {
            println!("done: {chunks} chunk(s), {skipped} unhandled packet(s)");
            return Ok(ExitCode::SUCCESS);
        }

        let raw = match connection.read_raw() {
            Ok(raw) => raw,
            Err(ProtocolError::Io(err))
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                println!("done: no packets for 10s ({chunks} chunk(s), {skipped} skipped)");
                return Ok(ExitCode::SUCCESS);
            }
            Err(ProtocolError::Io(err)) if err.kind() == io::ErrorKind::UnexpectedEof => {
                println!("connection closed ({chunks} chunk(s), {skipped} skipped)");
                return Ok(ExitCode::SUCCESS);
            }
            Err(err) => return Err(format!("read failed: {err}")),
        };

        match ClientboundPlay::decode(raw) {
            Ok(ClientboundPlay::KeepAlive(packet)) => {
                println!("keep alive {}", packet.id);
                connection
                    .send(&packet)
                    .map_err(|err| format!("keep-alive reply failed: {err}"))?;
            }
            Ok(ClientboundPlay::JoinGame(join)) => {
                has_sky_light = join.has_sky_light();
                println!(
                    "join game: entity {} mode {} dimension {} difficulty {} max {} type {:?} sky_light {}",
                    join.entity_id,
                    join.gamemode,
                    join.dimension,
                    join.difficulty,
                    join.max_players,
                    join.level_type,
                    has_sky_light
                );
            }
            Ok(ClientboundPlay::SetCompression(set)) => {
                connection.set_compression_threshold(set.threshold);
                println!("compression threshold {}", set.threshold);
            }
            Ok(ClientboundPlay::PlayerPositionLook(position)) => {
                println!(
                    "position {} {} {} yaw {} pitch {} flags {:#04x}",
                    position.x,
                    position.y,
                    position.z,
                    position.yaw,
                    position.pitch,
                    position.flags
                );
                connection
                    .send(&position.reply())
                    .map_err(|err| format!("position reply failed: {err}"))?;
            }
            Ok(ClientboundPlay::ChunkData(chunk)) => match chunk.decode_sections(has_sky_light) {
                Ok(decoded) => {
                    chunks += 1;
                    if chunks <= 5 {
                        println!(
                            "chunk ({}, {}): {} section(s), {} non-air block(s), biomes {}",
                            chunk.chunk_x,
                            chunk.chunk_z,
                            decoded.sections.len(),
                            decoded.non_air_blocks(),
                            decoded.biomes.is_some()
                        );
                    }
                }
                Err(err) => eprintln!("bad chunk ({}, {}): {err}", chunk.chunk_x, chunk.chunk_z),
            },
            Ok(ClientboundPlay::MapChunkBulk(bulk)) => match bulk.decode_chunks() {
                Ok(columns) => {
                    for column in &columns {
                        chunks += 1;
                        if chunks <= 5 {
                            println!(
                                "bulk chunk ({}, {}): {} section(s), {} non-air block(s)",
                                column.chunk_x,
                                column.chunk_z,
                                column.chunk.sections.len(),
                                column.chunk.non_air_blocks()
                            );
                        }
                    }
                }
                Err(err) => eprintln!("bad bulk chunk packet: {err}"),
            },
            Ok(ClientboundPlay::BlockChange(change)) => {
                println!(
                    "block change ({}, {}, {}) -> state {:#06x}",
                    change.location.x, change.location.y, change.location.z, change.block_state
                );
            }
            Ok(ClientboundPlay::MultiBlockChange(changes)) => {
                println!(
                    "multi block change in chunk ({}, {}): {} record(s)",
                    changes.chunk_x,
                    changes.chunk_z,
                    changes.records.len()
                );
            }
            Ok(ClientboundPlay::Chat(chat)) => {
                println!("chat [{}]: {}", chat.position, chat.json);
            }
            Ok(ClientboundPlay::Disconnect(disconnect)) => {
                println!("disconnected: {}", disconnect.reason);
                return Ok(ExitCode::SUCCESS);
            }
            Ok(ClientboundPlay::Unknown(raw)) => {
                skipped += 1;
                if skipped <= 8 {
                    println!(
                        "unhandled packet {:#04x} ({} body bytes)",
                        raw.id,
                        raw.body.len()
                    );
                }
            }
            Err(err) => eprintln!("bad packet: {err}"),
        }
    }
}

fn parse_port(value: Option<String>) -> Result<u16, String> {
    match value {
        Some(value) => value
            .parse::<u16>()
            .map_err(|_| format!("invalid port {value:?}")),
        None => Ok(DEFAULT_PORT),
    }
}

fn connect(host: &str, port: u16) -> Result<TcpStream, String> {
    let address = (host, port)
        .to_socket_addrs()
        .map_err(|err| format!("cannot resolve {host}:{port}: {err}"))?
        .next()
        .ok_or_else(|| format!("{host}:{port} did not resolve to an address"))?;
    let stream = TcpStream::connect_timeout(&address, Duration::from_secs(10))
        .map_err(|err| format!("cannot connect to {host}:{port}: {err}"))?;
    stream
        .set_nodelay(true)
        .map_err(|err| format!("cannot disable Nagle: {err}"))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|err| format!("cannot set write timeout: {err}"))?;
    Ok(stream)
}
