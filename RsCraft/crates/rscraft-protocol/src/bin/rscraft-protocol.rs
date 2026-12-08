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

use rscraft_protocol::{
    Animation, BlockDig, ClientboundPlay, Connection, Position, ProtocolError,
    ServerboundHeldItemChange, dig_status, login_offline, status_ping,
};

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
    let mut entities = 0usize;
    let mut entity_moves = 0usize;
    let mut player_pos: Option<(f64, f64, f64)> = None;
    let mut sent_actions = false;

    loop {
        if Instant::now() >= deadline {
            println!(
                "done: {chunks} chunk(s), {entities} entity spawn(s), \
                 {entity_moves} movement(s), {skipped} unhandled packet(s)"
            );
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
                println!(
                    "done: no packets for 10s ({chunks} chunk(s), {entities} entity spawn(s), \
                     {entity_moves} movement(s), {skipped} skipped)"
                );
                return Ok(ExitCode::SUCCESS);
            }
            Err(ProtocolError::Io(err)) if err.kind() == io::ErrorKind::UnexpectedEof => {
                println!(
                    "connection closed ({chunks} chunk(s), {entities} entity spawn(s), \
                     {entity_moves} movement(s), {skipped} skipped)"
                );
                return Ok(ExitCode::SUCCESS);
            }
            Err(err) => return Err(format!("read failed: {err}")),
        };

        if !sent_actions
            && chunks > 0
            && let Some((px, py, pz)) = player_pos
        {
            let location =
                Position::new(px.floor() as i32, py.floor() as i32 - 1, pz.floor() as i32);
            connection
                .send(&ServerboundHeldItemChange { slot: 0 })
                .map_err(|err| format!("held-item send failed: {err}"))?;
            connection
                .send(&Animation)
                .map_err(|err| format!("animation send failed: {err}"))?;
            connection
                .send(&BlockDig {
                    status: dig_status::STARTED,
                    location,
                    face: 1,
                })
                .map_err(|err| format!("dig start failed: {err}"))?;
            connection
                .send(&BlockDig {
                    status: dig_status::FINISHED,
                    location,
                    face: 1,
                })
                .map_err(|err| format!("dig finish failed: {err}"))?;
            println!(
                "sent held item 0, arm animation, dig start/finish at ({}, {}, {})",
                location.x, location.y, location.z
            );
            sent_actions = true;
        }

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
                player_pos = Some((position.x, position.y, position.z));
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
            Ok(ClientboundPlay::UpdateHealth(health)) => {
                println!(
                    "health {:.1} food {} saturation {:.1}",
                    health.health, health.food, health.food_saturation
                );
            }
            Ok(ClientboundPlay::HeldItemChange(held)) => {
                println!("held item slot {}", held.slot);
            }
            Ok(ClientboundPlay::NamedEntitySpawn(spawn)) => {
                entities += 1;
                if entities <= 8 {
                    println!(
                        "player spawn {} uuid {:02x?} at {:.3} {:.3} {:.3} item {} metadata {} B",
                        spawn.entity_id,
                        spawn.player_uuid,
                        f64::from(spawn.x) / 32.0,
                        f64::from(spawn.y) / 32.0,
                        f64::from(spawn.z) / 32.0,
                        spawn.current_item,
                        spawn.metadata.len()
                    );
                }
            }
            Ok(ClientboundPlay::SpawnObject(spawn)) => {
                entities += 1;
                if entities <= 8 {
                    println!(
                        "object spawn {} kind {} at {:.3} {:.3} {:.3}",
                        spawn.entity_id,
                        spawn.kind,
                        f64::from(spawn.x) / 32.0,
                        f64::from(spawn.y) / 32.0,
                        f64::from(spawn.z) / 32.0
                    );
                }
            }
            Ok(ClientboundPlay::SpawnMob(spawn)) => {
                entities += 1;
                if entities <= 8 {
                    println!(
                        "mob spawn {} kind {} at {:.3} {:.3} {:.3} metadata {} B",
                        spawn.entity_id,
                        spawn.kind,
                        f64::from(spawn.x) / 32.0,
                        f64::from(spawn.y) / 32.0,
                        f64::from(spawn.z) / 32.0,
                        spawn.metadata.len()
                    );
                }
            }
            Ok(ClientboundPlay::SpawnExperienceOrb(spawn)) => {
                entities += 1;
                if entities <= 8 {
                    println!("orb spawn {} count {}", spawn.entity_id, spawn.count);
                }
            }
            Ok(ClientboundPlay::DestroyEntities(destroy)) => {
                if entities <= 8 || destroy.entity_ids.len() > 4 {
                    println!("destroy entities {:?}", destroy.entity_ids);
                }
            }
            Ok(ClientboundPlay::EntityVelocity(velocity)) => {
                entity_moves += 1;
                if entity_moves <= 4 {
                    println!("entity velocity {:?}", velocity);
                }
            }
            Ok(ClientboundPlay::Entity(_)) => {}
            Ok(ClientboundPlay::EntityRelativeMove(movement)) => {
                entity_moves += 1;
                if entity_moves <= 4 {
                    println!("entity relative move {:?}", movement);
                }
            }
            Ok(ClientboundPlay::EntityLook(look)) => {
                entity_moves += 1;
                if entity_moves <= 4 {
                    println!("entity look {:?}", look);
                }
            }
            Ok(ClientboundPlay::EntityMoveLook(movement)) => {
                entity_moves += 1;
                if entity_moves <= 4 {
                    println!("entity move+look {:?}", movement);
                }
            }
            Ok(ClientboundPlay::EntityTeleport(teleport)) => {
                entity_moves += 1;
                if entity_moves <= 4 {
                    println!("entity teleport {:?}", teleport);
                }
            }
            Ok(ClientboundPlay::EntityHeadLook(look)) => {
                entity_moves += 1;
                if entity_moves <= 4 {
                    println!("entity head look {:?}", look);
                }
            }
            Ok(ClientboundPlay::OpenWindow(window)) => {
                println!(
                    "open window {} type {:?} title {:?} slots {} entity {:?}",
                    window.window_id,
                    window.inventory_type,
                    window.window_title,
                    window.slot_count,
                    window.entity_id
                );
            }
            Ok(ClientboundPlay::CloseWindow(window)) => {
                println!("close window {}", window.window_id);
            }
            Ok(ClientboundPlay::SetSlot(set)) => {
                println!(
                    "set slot window {} slot {} item {} x{}",
                    set.window_id, set.slot, set.item.item_id, set.item.count
                );
            }
            Ok(ClientboundPlay::WindowItems(items)) => {
                println!(
                    "window {} items: {} slot(s), {} non-empty",
                    items.window_id,
                    items.items.len(),
                    items.items.iter().filter(|item| !item.is_empty()).count()
                );
            }
            Ok(ClientboundPlay::ConfirmTransaction(confirm)) => {
                println!(
                    "transaction {} action {} accepted {}",
                    confirm.window_id, confirm.action, confirm.accepted
                );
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
