//! Tests for the ECS: spawning, despawning, components, queries and the `Component` derive.

use super::{Component, Entity, World};

// Plain data types double as components thanks to the blanket `Component` impl.
#[derive(Debug, PartialEq, Clone, Copy)]
struct Position {
    x: i32,
    y: i32,
}

#[derive(Debug, PartialEq)]
struct Health(i32);

// A zero-sized "tag" component.
struct Player;

#[test]
fn spawn_yields_distinct_live_entities() {
    let mut world = World::new();
    assert!(world.is_empty());

    let a = world.spawn();
    let b = world.spawn();
    assert_ne!(a, b);
    assert!(world.is_alive(a));
    assert!(world.is_alive(b));
    assert_eq!(world.len(), 2);
}

#[test]
fn insert_get_and_get_mut_round_trip() {
    let mut world = World::new();
    let e = world.spawn();

    assert_eq!(world.insert(e, Position { x: 1, y: 2 }), None);
    assert_eq!(world.get::<Position>(e), Some(&Position { x: 1, y: 2 }));

    world.get_mut::<Position>(e).unwrap().x = 9;
    assert_eq!(world.get::<Position>(e), Some(&Position { x: 9, y: 2 }));

    // Re-inserting returns the previous value.
    assert_eq!(
        world.insert(e, Position { x: 0, y: 0 }),
        Some(Position { x: 9, y: 2 })
    );
}

#[test]
fn components_are_independent_per_type_and_entity() {
    let mut world = World::new();
    let a = world.spawn();
    let b = world.spawn();

    world.insert(a, Position { x: 1, y: 1 });
    world.insert(a, Health(100));
    world.insert(b, Health(50));

    assert!(world.contains::<Position>(a));
    assert!(!world.contains::<Position>(b), "b never got a Position");
    assert_eq!(world.get::<Health>(a), Some(&Health(100)));
    assert_eq!(world.get::<Health>(b), Some(&Health(50)));
    // A component type never inserted anywhere is simply absent.
    assert!(!world.contains::<Player>(a));
}

#[test]
fn remove_takes_the_component_out() {
    let mut world = World::new();
    let e = world.spawn();
    world.insert(e, Health(7));

    assert_eq!(world.remove::<Health>(e), Some(Health(7)));
    assert!(!world.contains::<Health>(e));
    assert_eq!(
        world.remove::<Health>(e),
        None,
        "second remove finds nothing"
    );
}

#[test]
fn despawn_frees_the_entity_and_its_components() {
    let mut world = World::new();
    let e = world.spawn();
    world.insert(e, Position { x: 3, y: 4 });
    assert_eq!(world.len(), 1);

    assert!(world.despawn(e));
    assert!(!world.is_alive(e));
    assert!(world.is_empty());
    assert_eq!(
        world.get::<Position>(e),
        None,
        "components go with the entity"
    );
    assert!(!world.despawn(e), "despawning twice is a no-op");
}

#[test]
fn recycled_index_does_not_alias_a_stale_handle() {
    let mut world = World::new();
    let old = world.spawn();
    world.insert(old, Health(1));
    world.despawn(old);

    // The next spawn reuses the same index but with a bumped generation.
    let new = world.spawn();
    assert_eq!(new.index(), old.index(), "index recycled");
    assert_ne!(new.generation(), old.generation(), "generation bumped");

    // The stale handle must not see the new entity's world.
    assert!(!world.is_alive(old));
    assert_eq!(world.get::<Health>(old), None);
    world.insert(new, Health(2));
    assert_eq!(world.get::<Health>(new), Some(&Health(2)));
    assert_eq!(world.get::<Health>(old), None, "stale handle stays dead");
}

#[test]
fn operations_on_a_dead_handle_are_inert() {
    let mut world = World::new();
    let e = world.spawn();
    world.despawn(e);

    assert_eq!(
        world.insert(e, Health(1)),
        None,
        "insert on dead is a no-op"
    );
    assert!(!world.contains::<Health>(e));
    assert_eq!(world.get_mut::<Health>(e), None);
    assert_eq!(world.remove::<Health>(e), None);
}

#[test]
fn query_visits_only_matching_live_entities() {
    let mut world = World::new();
    let a = world.spawn();
    let b = world.spawn();
    let c = world.spawn();
    world.insert(a, Position { x: 1, y: 0 });
    world.insert(c, Position { x: 3, y: 0 });
    world.insert(b, Health(10)); // b has no Position

    let mut seen: Vec<(Entity, i32)> = world.query::<Position>().map(|(e, p)| (e, p.x)).collect();
    seen.sort_by_key(|(e, _)| e.index());
    assert_eq!(seen, vec![(a, 1), (c, 3)]);
}

#[test]
fn query_mut_updates_in_place() {
    let mut world = World::new();
    let a = world.spawn();
    let b = world.spawn();
    world.insert(a, Position { x: 1, y: 1 });
    world.insert(b, Position { x: 2, y: 2 });

    for (_e, pos) in world.query_mut::<Position>() {
        pos.x *= 10;
    }
    assert_eq!(world.get::<Position>(a), Some(&Position { x: 10, y: 1 }));
    assert_eq!(world.get::<Position>(b), Some(&Position { x: 20, y: 2 }));
}

#[test]
fn query_on_unknown_component_is_empty() {
    let world = World::new();
    assert_eq!(world.query::<Position>().count(), 0);
}

#[test]
fn a_system_is_just_a_function_over_the_world() {
    fn apply_damage(world: &mut World) {
        for (_e, hp) in world.query_mut::<Health>() {
            hp.0 -= 5;
        }
    }

    let mut world = World::new();
    let e = world.spawn();
    world.insert(e, Health(20));
    apply_damage(&mut world);
    apply_damage(&mut world);
    assert_eq!(world.get::<Health>(e), Some(&Health(10)));
}

#[derive(Component, Debug, PartialEq)]
struct Angle(f32);

#[derive(Component)]
struct Movement([f32; 3], [f32; 3]);

#[derive(Component)]
struct Named(
    /// A doc comment is an attribute too, and must not disturb the marker.
    #[as_ref]
    String,
    u32,
);

#[derive(Component)]
struct Color<T: Copy>([T; 4]);

#[derive(Component)]
struct Grid<T, const N: usize>([T; N], usize)
where
    T: Copy;

#[derive(Component)]
struct Label<'a>(&'a str);

#[derive(Component)]
struct Tagged<T>(u32, T);

#[derive(Component)]
struct Marked(#[as_ref] u8);

#[test]
fn one_field_converts_both_ways() {
    assert_eq!(Angle(0.5), Angle::from(0.5));
    assert_eq!(0.5, f32::from(Angle(0.5)));
}

#[test]
fn fields_of_one_type_keep_their_order() {
    let movement = Movement::from(([1.0; 3], [2.0; 3]));
    assert_eq!([1.0; 3], movement.0);
    assert_eq!([2.0; 3], movement.1);

    let (first, second) = movement.into();
    assert_eq!(([1.0; 3], [2.0; 3]), (first, second));
}

#[test]
fn fields_of_different_types_convert_as_a_tuple() {
    let (name, count) = Named::from(("a".to_string(), 1)).into();
    assert_eq!(("a".to_string(), 1), (name, count));
}

#[test]
fn generic_structs_convert() {
    let channels: [u8; 4] = Color::from([1, 2, 3, 4]).into();
    assert_eq!([1, 2, 3, 4], channels);

    let (cells, width) = Grid::from(([1_u8, 2], 7)).into();
    assert_eq!(([1, 2], 7), (cells, width));

    let text: &str = Label::from("x").into();
    assert_eq!("x", text);
}

#[test]
fn a_bare_type_parameter_is_allowed_among_several_fields() {
    let (id, tag) = Tagged::from((1, "x")).into();
    assert_eq!((1, "x"), (id, tag));
}

#[test]
fn one_field_is_borrowed_without_a_marker() {
    let mut angle = Angle(0.5);
    assert_eq!(&0.5, angle.as_ref());

    *angle.as_mut() = 1.5;
    assert_eq!(Angle(1.5), angle);
}

#[test]
fn a_marked_field_is_borrowed() {
    let mut named = Named("a".to_string(), 1);
    let name: &mut String = named.as_mut();
    name.push('b');

    let name: &String = named.as_ref();
    assert_eq!("ab", name);
    assert_eq!(1, named.1);
}

#[test]
fn a_marker_on_a_single_field_changes_nothing() {
    let mut marked = Marked(3);
    assert_eq!(&3, marked.as_ref());

    *marked.as_mut() = 4;
    assert_eq!(4, marked.0);
}

#[test]
fn a_derived_component_is_stored_like_any_other() {
    let mut world = World::new();
    let e = world.spawn();
    world.insert(e, Angle(0.5));
    assert_eq!(Some(&Angle(0.5)), world.get::<Angle>(e));
}

#[test]
fn a_struct_from_a_macro_converts() {
    // `$inner` reaches the derive inside an invisible group.
    macro_rules! wrapper {
        ($name:ident, $inner:ty) => {
            #[derive(Component)]
            struct $name($inner);
        };
    }
    wrapper!(Mass, f32);

    assert_eq!(2.0, f32::from(Mass::from(2.0)));
}

/// Declares names that would capture `From` or `std::` in the generated code.
mod shadowing {
    #[allow(dead_code)]
    trait From {}
    #[allow(dead_code)]
    mod std {}

    #[derive(super::Component)]
    pub struct Shadowed(pub u8);
}

#[test]
fn shadowed_names_do_not_matter() {
    assert_eq!(3, u8::from(shadowing::Shadowed::from(3)));
}

#[test]
fn a_private_type_can_be_wrapped() {
    #[derive(Debug, PartialEq)]
    struct Secret;
    #[derive(Component)]
    pub struct Open(Secret);

    assert_eq!(Secret, Open::from(Secret).into());
}
