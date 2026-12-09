//! Save game bridge: the live [`rscraft_world::World`] and the 1.8.9 Anvil
//! format from `rscraft-save`.
//!
//! The world is small (the loaded chunks are written whole), so a save is one
//! region rebuild per region file, joined with the chunk data already on disk.
//! Reusing the on-disk [`rscraft_save::Chunk`] as the base keeps everything this
//! milestone does not model: mobs, dropped items, chests, signs and any tag a
//! newer format adds. Only the block arrays, data and height map are rewritten.
//!
//! Player position and look are not part of an Anvil chunk; they live in a
//! tiny `player.txt` next to the regions.

use rscraft_save::Chunk as SaveChunk;
use rscraft_save::chunk::{CHUNK_HEIGHT as SAVE_HEIGHT, SECTION_COUNT};
use rscraft_save::level::LevelDat;
use rscraft_save::region::{self, Region};
use rscraft_save::world::WorldDir;
use rscraft_world::block::Block;
use rscraft_world::chunk::Chunk as WorldChunk;
use rscraft_world::world::World;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where the player was, saved beside the chunks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerSave {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Minecraft yaw in degrees (0 = +Z, 90 = -X).
    pub yaw: f32,
    /// Camera pitch in radians.
    pub pitch: f32,
}

impl Default for PlayerSave {
    fn default() -> Self {
        Self {
            x: 7.5,
            y: 6.0,
            z: 40.5,
            yaw: 180.0,
            pitch: 0.0,
        }
    }
}

/// A save folder: `level.dat`, `region/` and `player.txt`.
#[derive(Debug)]
pub struct SaveGame {
    root: PathBuf,
    /// The chunks as they were on disk, so entities and unknown tags survive a
    /// rewrite. Removed as each chunk is written.
    originals: BTreeMap<(i32, i32), SaveChunk>,
}

impl SaveGame {
    /// The world folder for a jar cache root: a sibling of `mc-cache`, so
    /// clearing the texture cache never deletes a world.
    pub fn path_for(cache_root: &Path) -> PathBuf {
        cache_root.parent().unwrap_or(cache_root).join("world")
    }

    /// Create the folder (and a default `level.dat`) if it does not exist.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root = root.into();
        std::fs::create_dir_all(root.join("region")).map_err(|e| e.to_string())?;
        let level = root.join("level.dat");
        if !level.is_file() {
            let mut dat = LevelDat::new();
            dat.set_i32("SpawnX", 7);
            dat.set_i32("SpawnY", 6);
            dat.set_i32("SpawnZ", 40);
            dat.set_str("LevelName", "RsCraft");
            dat.write(&level).map_err(|e| e.to_string())?;
        }
        Ok(Self {
            root,
            originals: BTreeMap::new(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Read every stored chunk into `world`, replacing matching flat chunks.
    ///
    /// Returns the number of chunks loaded. A corrupt save is reported but the
    /// caller can keep playing on the fresh world.
    pub fn load_into(&mut self, world: &mut World) -> Result<usize, String> {
        let dir = WorldDir::open(&self.root).map_err(|e| e.to_string())?;
        let mut loaded = 0;
        dir.for_each_chunk(|stored| {
            let mut chunk = WorldChunk::new(stored.x, stored.z);
            for y in 0..SAVE_HEIGHT as i32 {
                for z in 0..16 {
                    for x in 0..16 {
                        let (id, meta) = stored.get_block(x, y, z);
                        if id != 0 {
                            chunk.set(
                                x as usize,
                                y as usize,
                                z as usize,
                                Block::from_raw((id << 4) | u16::from(meta)),
                            );
                        }
                    }
                }
            }
            world.insert(chunk);
            self.originals.insert((stored.x, stored.z), stored.clone());
            loaded += 1;
            Ok(())
        })
        .map_err(|e| e.to_string())?;
        Ok(loaded)
    }

    /// Write every chunk of `world` back, reusing the stored chunk for
    /// unmodelled data, and save the player.
    pub fn save(&mut self, world: &World, player: PlayerSave) -> Result<(), String> {
        // Build one region per touched region so each file is swapped atomically.
        let mut regions: BTreeMap<(i32, i32), Region> = BTreeMap::new();
        let mut written = 0;
        for chunk in world.chunks() {
            let (rx, rz) = region::region_of(chunk.x(), chunk.z());
            let region = regions
                .entry((rx, rz))
                .or_insert_with(|| Region::new(rx, rz));
            let base = self.originals.remove(&(chunk.x(), chunk.z()));
            let saved = to_save_chunk(chunk, base);
            region
                .insert_chunk(chunk.x(), chunk.z(), saved, 0)
                .map_err(|e| e.to_string())?;
            written += 1;
        }
        for ((_, _), region) in &regions {
            region
                .write_to(
                    &self
                        .root
                        .join("region")
                        .join(format!("r.{}.{}.mca", region.rx, region.rz)),
                )
                .map_err(|e| e.to_string())?;
        }
        self.write_player(player)?;
        log::info!(
            "world saved: {written} chunk(s), {} region file(s), {}",
            regions.len(),
            self.root.display()
        );
        Ok(())
    }

    /// Player state from `player.txt`, if it exists and parses.
    pub fn load_player(&self) -> Option<PlayerSave> {
        let text = std::fs::read_to_string(self.root.join("player.txt")).ok()?;
        let mut parts = text.split_whitespace();
        let mut next = || parts.next()?.parse::<f64>().ok();
        let x = next()?;
        let y = next()?;
        let z = next()?;
        let yaw = next()? as f32;
        let pitch = next()? as f32;
        if !(x.is_finite()
            && y.is_finite()
            && z.is_finite()
            && (0.0..SAVE_HEIGHT as f64).contains(&y))
        {
            return None;
        }
        Some(PlayerSave {
            x,
            y,
            z,
            yaw,
            pitch,
        })
    }

    fn write_player(&self, player: PlayerSave) -> Result<(), String> {
        let text = format!(
            "{:.6} {:.6} {:.6} {:.6} {:.6}\n",
            player.x, player.y, player.z, player.yaw, player.pitch
        );
        let path = self.root.join("player.txt");
        let tmp = path.with_extension("txt.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Convert one live chunk to Anvil, starting from the stored chunk when there
/// is one so `Entities` / `TileEntities` / unknown tags survive.
fn to_save_chunk(chunk: &WorldChunk, base: Option<SaveChunk>) -> SaveChunk {
    let mut out = base.unwrap_or_else(|| SaveChunk::new(chunk.x(), chunk.z()));
    out.x = chunk.x();
    out.z = chunk.z();
    for section_y in 0..SECTION_COUNT {
        if chunk.section_is_empty(section_y) {
            // Drop any section the stored chunk had here.
            out.sections[section_y] = None;
            continue;
        }
        let section = out.section_mut(section_y);
        for ly in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    let block = chunk.get(x, section_y * 16 + ly, z);
                    section.set_block(x, ly, z, block.id(), block.meta());
                }
            }
        }
    }
    out.recompute_height_map();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_save::Tag;
    use rscraft_world::flat::flat_world;
    use rscraft_world::world::ChunkPos;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rscraft-savegame-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn an_edited_world_round_trips_through_anvil() {
        let dir = temp_dir("roundtrip");
        let mut world = flat_world(1);
        let pos = ChunkPos::new(0, 0);
        world
            .chunk_mut(pos)
            .expect("chunk")
            .set(3, 6, 4, Block::new(1, 1)); // granite on the surface
        world
            .chunk_mut(pos)
            .expect("chunk")
            .set(5, 6, 5, Block::AIR); // a hole

        let mut save = SaveGame::open(&dir).expect("open");
        let player = PlayerSave {
            x: 8.25,
            y: 7.0,
            z: -3.5,
            yaw: 45.0,
            pitch: -0.25,
        };
        save.save(&world, player).expect("save");
        assert!(dir.join("level.dat").is_file());
        assert!(dir.join("region/r.0.0.mca").is_file());

        let mut loaded = World::new();
        let mut back = SaveGame::open(&dir).expect("reopen");
        let count = back.load_into(&mut loaded).expect("load");
        assert_eq!(count, 9);
        let chunk = loaded.chunk(pos).expect("chunk back");
        assert_eq!(chunk.get(3, 6, 4), Block::new(1, 1));
        assert_eq!(chunk.get(5, 6, 5), Block::AIR);
        assert_eq!(chunk.get(0, 0, 0), Block::BEDROCK);
        assert_eq!(back.load_player(), Some(player));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_save_keeps_unmodelled_chunk_data() {
        let dir = temp_dir("preserve");
        let world = flat_world(0);
        let mut save = SaveGame::open(&dir).expect("open");
        save.save(&world, PlayerSave::default())
            .expect("first save");

        // Pretend the chunk carries a tile entity from a previous session.
        let mut stored = SaveChunk::new(0, 0);
        stored.tile_entities = Tag::List(vec![Tag::Compound(vec![(
            "id".into(),
            Tag::String("Chest".into()),
        )])]);
        let mut region = Region::new(0, 0);
        region.insert_chunk(0, 0, stored, 0).expect("insert");
        region
            .write_to(&dir.join("region/r.0.0.mca"))
            .expect("write");

        let mut back = SaveGame::open(&dir).expect("reopen");
        let mut loaded = World::new();
        back.load_into(&mut loaded).expect("load");
        back.save(&loaded, PlayerSave::default()).expect("resave");

        let raw = region::RegionFile::open(&dir.join("region/r.0.0.mca")).expect("file");
        let chunk = raw
            .read_chunk(region::index_of(0, 0))
            .expect("read")
            .expect("some");
        assert_eq!(
            chunk.tile_entities,
            Tag::List(vec![Tag::Compound(vec![(
                "id".into(),
                Tag::String("Chest".into()),
            )])])
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_world_folder_sits_beside_the_texture_cache() {
        let root = PathBuf::from("/data/user/0/dev.rscraft.play/files/mc-cache");
        assert_eq!(
            SaveGame::path_for(&root),
            PathBuf::from("/data/user/0/dev.rscraft.play/files/world")
        );
    }
}
