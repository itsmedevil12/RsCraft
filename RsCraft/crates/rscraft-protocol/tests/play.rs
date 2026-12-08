//! Byte-level checks for the 1.8.9 play packets added for entities, health,
//! inventory windows and interaction.

use rscraft_protocol::{
    Animation, BlockDig, BlockPlace, ClientboundPlay, CloseWindow, ConfirmTransaction,
    DestroyEntities, Entity, EntityHeadLook, EntityLook, EntityMoveLook, EntityRelativeMove,
    EntityTeleport, EntityVelocity, HeldItemChange, NamedEntitySpawn, OpenWindow, Packet, Position,
    ServerboundCloseWindow, ServerboundConfirmTransaction, ServerboundFlying,
    ServerboundHeldItemChange, ServerboundLook, ServerboundPlay, ServerboundPosition, SetSlot,
    SlotData, SpawnExperienceOrb, SpawnMob, SpawnObject, UpdateHealth, Velocity, WindowClick,
    WindowItems, dig_status,
};

fn roundtrip<P>(packet: P)
where
    P: Packet + PartialEq + std::fmt::Debug,
{
    let raw = packet.to_raw().expect("encode");
    assert_eq!(raw.id, P::ID);
    let decoded = P::from_raw(&raw).expect("decode");
    assert_eq!(decoded, packet);
}

fn slot(item: i16, count: i8) -> SlotData {
    SlotData::new(item, count, 0)
}

#[test]
fn health_held_item_and_entity_spawns_round_trip() {
    roundtrip(UpdateHealth {
        health: 20.0,
        food: 20,
        food_saturation: 5.0,
    });
    roundtrip(HeldItemChange { slot: 4 });

    let uuid = [
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
        0x10,
    ];
    roundtrip(NamedEntitySpawn {
        entity_id: 12,
        player_uuid: uuid,
        x: 32,
        y: 64 * 32,
        z: -32,
        yaw: 90,
        pitch: -10,
        current_item: 0,
        metadata: vec![0x7f],
    });
    roundtrip(SpawnObject {
        entity_id: 13,
        kind: 2,
        x: 1,
        y: 2,
        z: 3,
        pitch: 0,
        yaw: 0,
        object_data: 0,
        velocity: None,
    });
    roundtrip(SpawnObject {
        entity_id: 14,
        kind: 60,
        x: 1,
        y: 2,
        z: 3,
        pitch: 0,
        yaw: 0,
        object_data: 1,
        velocity: Some(Velocity {
            x: 10,
            y: 20,
            z: -30,
        }),
    });
    roundtrip(SpawnMob {
        entity_id: 15,
        kind: 90,
        x: 0,
        y: 0,
        z: 0,
        yaw: 0,
        pitch: 0,
        head_pitch: 0,
        velocity: Velocity { x: 1, y: 2, z: 3 },
        metadata: vec![0x7f],
    });
    roundtrip(SpawnExperienceOrb {
        entity_id: 16,
        x: 1,
        y: 2,
        z: 3,
        count: 7,
    });
    roundtrip(EntityVelocity {
        entity_id: 15,
        velocity: Velocity { x: -1, y: 0, z: 1 },
    });
    roundtrip(DestroyEntities {
        entity_ids: vec![1, 2, 300],
    });
    roundtrip(Entity);
}

#[test]
fn entity_movement_round_trips() {
    roundtrip(EntityRelativeMove {
        entity_id: 5,
        dx: 1,
        dy: -2,
        dz: 3,
        on_ground: true,
    });
    roundtrip(EntityLook {
        entity_id: 5,
        yaw: 10,
        pitch: -20,
        on_ground: false,
    });
    roundtrip(EntityMoveLook {
        entity_id: 5,
        dx: 1,
        dy: 2,
        dz: 3,
        yaw: 4,
        pitch: 5,
        on_ground: true,
    });
    roundtrip(EntityTeleport {
        entity_id: 5,
        x: 320,
        y: 640,
        z: -320,
        yaw: 0,
        pitch: 0,
        on_ground: true,
    });
    roundtrip(EntityHeadLook {
        entity_id: 5,
        head_yaw: 64,
    });
}

#[test]
fn inventory_windows_round_trip_with_slots_and_nbt() {
    roundtrip(OpenWindow {
        window_id: 0,
        inventory_type: "minecraft:chest".to_owned(),
        window_title: "Chest".to_owned(),
        slot_count: 27,
        entity_id: None,
    });
    roundtrip(OpenWindow {
        window_id: 1,
        inventory_type: "EntityHorse".to_owned(),
        window_title: "Horse".to_owned(),
        slot_count: 2,
        entity_id: Some(42),
    });
    roundtrip(CloseWindow { window_id: 3 });
    roundtrip(SetSlot {
        window_id: 0,
        slot: 9,
        item: SlotData::new(1, 64, 0),
    });
    roundtrip(SetSlot {
        window_id: -1,
        slot: 36,
        item: SlotData::empty(),
    });
    roundtrip(WindowItems {
        window_id: 2,
        items: vec![SlotData::empty(), slot(276, 1), SlotData::empty()],
    });
    roundtrip(ConfirmTransaction {
        window_id: 0,
        action: 7,
        accepted: true,
    });

    // A compound NBT tag with one int, to exercise the tag walker.
    let nbt = vec![
        10, 0, 0, // TAG_Compound, empty name
        3, 0, 1, b'x', 0, 0, 0, 42, // TAG_Int "x" = 42
        0,  // TAG_End
    ];
    roundtrip(SetSlot {
        window_id: 0,
        slot: 0,
        item: SlotData {
            item_id: 276,
            count: 1,
            damage: 0,
            nbt,
        },
    });
}

#[test]
fn nbt_lists_and_arrays_are_skipped() {
    let nbt = vec![
        10, 0, 0, // compound
        9, 0, 1, b'l', 3, 0, 0, 0, 2, // TAG_List "l", int elements, 2
        0, 0, 0, 1, 0, 0, 0, 2, // two ints
        7, 0, 1, b'b', 0, 0, 0, 3, 1, 2, 3, // byte array
        11, 0, 1, b'i', 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2, // int array
        0,
    ];
    let packet = SetSlot {
        window_id: 0,
        slot: 0,
        item: SlotData {
            item_id: 276,
            count: 1,
            damage: 0,
            nbt,
        },
    };
    roundtrip(packet);
}

#[test]
fn malformed_nbt_is_an_error_not_a_panic() {
    // TAG_Compound whose child claims a 5-byte name but only one byte follows.
    let nbt = vec![10, 0, 0, 3, 0, 5, b'x'];
    let packet = SetSlot {
        window_id: 0,
        slot: 0,
        item: SlotData {
            item_id: 276,
            count: 1,
            damage: 0,
            nbt,
        },
    };
    let raw = packet.to_raw().unwrap();
    assert!(SetSlot::from_raw(&raw).is_err());

    // Unknown tag type.
    let raw = rscraft_protocol::RawPacket::new(0x2f, vec![0, 0, 1, 1, 0, 1, 0, 0, 99]);
    assert!(SetSlot::from_raw(&raw).is_err());
}

#[test]
fn serverbound_movement_and_interaction_round_trip() {
    roundtrip(ServerboundFlying { on_ground: true });
    roundtrip(ServerboundPosition {
        x: 1.5,
        y: 64.0,
        z: -2.5,
        on_ground: false,
    });
    roundtrip(ServerboundLook {
        yaw: 90.0,
        pitch: -30.0,
        on_ground: true,
    });
    roundtrip(BlockDig {
        status: dig_status::STARTED,
        location: Position::new(10, 64, -3),
        face: 1,
    });
    roundtrip(BlockDig {
        status: dig_status::FINISHED,
        location: Position::new(10, 64, -3),
        face: 1,
    });
    roundtrip(BlockPlace {
        location: Position::new(10, 65, -3),
        direction: 1,
        held_item: SlotData::new(1, 64, 0),
        cursor_x: 8,
        cursor_y: 16,
        cursor_z: 8,
    });
    roundtrip(ServerboundHeldItemChange { slot: 4 });
    roundtrip(Animation);
    roundtrip(ServerboundCloseWindow { window_id: 0 });
    roundtrip(WindowClick {
        window_id: 0,
        slot: 36,
        mouse_button: 0,
        action: 3,
        mode: 0,
        clicked_item: SlotData::new(1, 1, 0),
    });
    roundtrip(ServerboundConfirmTransaction {
        window_id: 0,
        action: 3,
        accepted: true,
    });
}

#[test]
fn block_dig_and_held_item_have_the_1_8_field_order() {
    let dig = BlockDig {
        status: dig_status::STARTED,
        location: Position::new(1, 2, 3),
        face: 1,
    };
    let raw = dig.to_raw().unwrap();
    assert_eq!(raw.id, 0x07);
    assert_eq!(raw.body[0], 0);
    let mut expected = vec![0];
    expected.extend_from_slice(&Position::new(1, 2, 3).to_raw().to_be_bytes());
    expected.push(1);
    assert_eq!(raw.body, expected);

    let held = ServerboundHeldItemChange { slot: 4 }.to_raw().unwrap();
    assert_eq!(held.id, 0x09);
    assert_eq!(held.body, vec![0, 4]);

    let client_held = HeldItemChange { slot: 4 }.to_raw().unwrap();
    assert_eq!(client_held.id, 0x09);
    assert_eq!(client_held.body, vec![4]);
}

#[test]
fn dispatchers_cover_the_new_packets_and_preserve_unknowns() {
    let raw = UpdateHealth {
        health: 1.0,
        food: 2,
        food_saturation: 3.0,
    }
    .to_raw()
    .unwrap();
    assert!(matches!(
        ClientboundPlay::decode(raw).unwrap(),
        ClientboundPlay::UpdateHealth(_)
    ));

    let raw = DestroyEntities {
        entity_ids: vec![1, 2],
    }
    .to_raw()
    .unwrap();
    assert!(matches!(
        ClientboundPlay::decode(raw).unwrap(),
        ClientboundPlay::DestroyEntities(_)
    ));

    let raw = ServerboundPlay::BlockDig(BlockDig {
        status: dig_status::FINISHED,
        location: Position::new(0, 0, 0),
        face: 0,
    })
    .to_raw()
    .unwrap();
    assert_eq!(raw.id, 0x07);
    assert_eq!(
        BlockDig::from_raw(&raw).unwrap(),
        BlockDig {
            status: dig_status::FINISHED,
            location: Position::new(0, 0, 0),
            face: 0,
        }
    );

    let unknown = rscraft_protocol::RawPacket::new(0x7e, vec![1, 2, 3]);
    assert_eq!(
        ClientboundPlay::decode(unknown.clone()).unwrap(),
        ClientboundPlay::Unknown(unknown)
    );
}

#[test]
fn every_truncation_of_an_inventory_packet_returns_an_error() {
    let packet = WindowItems {
        window_id: 1,
        items: vec![SlotData::new(1, 1, 0), SlotData::empty(), slot(276, 1)],
    };
    let raw = packet.to_raw().unwrap();
    for cut in 0..raw.body.len() {
        let truncated = rscraft_protocol::RawPacket::new(raw.id, raw.body[..cut].to_vec());
        assert!(
            WindowItems::from_raw(&truncated).is_err(),
            "prefix {cut} decoded"
        );
    }
}
