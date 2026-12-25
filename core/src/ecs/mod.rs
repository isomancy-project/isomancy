//! A minimal Entity–Component–System.
//!
//! Deliberately small (PRD Q1): the machinery to represent game objects as
//! **entities** carrying composable **component** data, operated on by
//! **systems** that are plain functions over the [`World`]. No archetypes, no
//! scheduler, no parallelism - those wait until a concrete need appears.
//!
//! - [`Entity`] - a lightweight id (index + **generation**). The generation
//!   means a freed id can't be confused with a newly reused one: an old handle
//!   to a despawned entity reads as dead even after its index is recycled.
//! - [`World`] - owns entities and their component storages. `spawn` / `despawn`,
//!   `insert` / `remove` / `get` / `get_mut`, and per-type `query` / `query_mut`.
//! - **Component** - any `'static` type is storable (blanket [`Component`] impl);
//!   game components (tiles, health, …) are defined in each game, never here.
//!   The optional [`derive(Component)`](derive@Component) only adds conversions
//!   and borrows between a tuple struct and its contents.
//! - **System** - just a function that takes `&mut World` (see [`System`]).
//!
//! Storage is one `Vec<Option<T>>` per component type, indexed by entity index
//! (C2) - simple, and swappable for a sparse set later behind this same API.
//!
//! ```
//! use isomancy_core::ecs::World;
//!
//! #[derive(PartialEq, Debug)]
//! struct Position { x: i32, y: i32 }
//! struct Frozen;
//!
//! let mut world = World::new();
//! let e = world.spawn();
//! world.insert(e, Position { x: 1, y: 2 });
//!
//! // A system is a plain function over the world.
//! fn drift(world: &mut World) {
//!     for (_entity, pos) in world.query_mut::<Position>() {
//!         pos.x += 1;
//!     }
//! }
//! drift(&mut world);
//!
//! assert_eq!(world.get::<Position>(e), Some(&Position { x: 2, y: 2 }));
//! assert!(!world.contains::<Frozen>(e));
//! ```

use std::any::{Any, TypeId};
use std::collections::HashMap;

pub use isomancy_core_derive::Component;

/// A lightweight handle to an entity: an `index` into the component storages
/// plus a `generation` that disambiguates reuse of that index.
///
/// Cheap to copy and compare. Holding one does **not** keep the entity alive;
/// after [`World::despawn`], the same handle reads as dead ([`World::is_alive`]
/// is `false`) even once a later [`World::spawn`] reuses its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    /// The entity's slot index (its position in each component storage).
    pub fn index(self) -> u32 {
        self.index
    }

    /// The generation stamped on this handle - bumped every time the slot is
    /// recycled, so a stale handle never matches the live occupant.
    pub fn generation(self) -> u32 {
        self.generation
    }
}

/// A system is any function that advances the world for a frame/step. Systems
/// are plain functions (no scheduler in v1); the game calls them in order.
///
/// This alias is documentation, not a requirement - a system that needs extra
/// inputs (delta time, input state) is just a function with more parameters.
pub type System = fn(&mut World);

/// The trait that makes a type storable as a component. Blanket-implemented for
/// every `'static` type, so game code never writes `impl Component` - any plain
/// data type just works.
pub trait Component: 'static {}
impl<T: 'static> Component for T {}

/// One component column: `data[i]` is the `T` (if any) of the entity at index
/// `i`. Indices line up across every storage and with the world's entity slots.
struct Storage<T> {
    data: Vec<Option<T>>,
}

impl<T> Storage<T> {
    fn new() -> Self {
        Self { data: Vec::new() }
    }

    /// Sets the component at `index`, growing to fit, and returns the previous
    /// value if one was there.
    fn set(&mut self, index: usize, value: T) -> Option<T> {
        if index >= self.data.len() {
            self.data.resize_with(index + 1, || None);
        }
        self.data[index].replace(value)
    }

    fn get(&self, index: usize) -> Option<&T> {
        self.data.get(index).and_then(Option::as_ref)
    }

    fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.data.get_mut(index).and_then(Option::as_mut)
    }

    fn take(&mut self, index: usize) -> Option<T> {
        self.data.get_mut(index).and_then(Option::take)
    }
}

/// Type-erased view of a [`Storage<T>`], so the world can keep one storage per
/// component type in a single map and still clear a despawned entity's slot
/// without knowing the concrete `T`.
trait AnyStorage: Any {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// Drops whatever component sits at `index` (used when an entity despawns).
    fn clear(&mut self, index: usize);
}

impl<T: Component> AnyStorage for Storage<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn clear(&mut self, index: usize) {
        if let Some(slot) = self.data.get_mut(index) {
            *slot = None;
        }
    }
}

/// Per-index bookkeeping: the current generation and whether the slot is live.
#[derive(Clone, Copy)]
struct Slot {
    generation: u32,
    alive: bool,
}

/// The container for all entities and their components - the shared state every
/// system reads and writes.
///
/// See the [module docs](self) for the model. Component types are registered
/// implicitly on first [`insert`](World::insert); there is nothing to declare up
/// front.
#[derive(Default)]
pub struct World {
    slots: Vec<Slot>,
    free: Vec<u32>,
    alive_count: usize,
    storages: HashMap<TypeId, Box<dyn AnyStorage>>,
}

impl World {
    /// An empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new entity and returns its handle. Reuses a freed index when
    /// one is available (with a bumped generation), otherwise appends a new slot.
    pub fn spawn(&mut self) -> Entity {
        self.alive_count += 1;
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.alive = true;
            Entity {
                index,
                generation: slot.generation,
            }
        } else {
            let index = self.slots.len() as u32;
            self.slots.push(Slot {
                generation: 0,
                alive: true,
            });
            Entity {
                index,
                generation: 0,
            }
        }
    }

    /// Removes an entity and all of its components. Returns `true` if it was
    /// alive; a stale or already-despawned handle is a no-op returning `false`.
    ///
    /// The slot's generation is bumped so every existing handle to it goes dead,
    /// and the index is freed for reuse.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        if !self.is_alive(entity) {
            return false;
        }
        let index = entity.index as usize;
        for storage in self.storages.values_mut() {
            storage.clear(index);
        }
        let slot = &mut self.slots[index];
        slot.alive = false;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(entity.index);
        self.alive_count -= 1;
        true
    }

    /// Whether `entity` refers to a currently-live entity (index in range, slot
    /// alive, and generations match - so recycled indices don't alias).
    pub fn is_alive(&self, entity: Entity) -> bool {
        self.slots
            .get(entity.index as usize)
            .is_some_and(|slot| slot.alive && slot.generation == entity.generation)
    }

    /// Number of live entities.
    pub fn len(&self) -> usize {
        self.alive_count
    }

    /// Whether there are no live entities.
    pub fn is_empty(&self) -> bool {
        self.alive_count == 0
    }

    /// Attaches a component to `entity`, returning the previous value if one was
    /// already present. A no-op returning `None` if the handle is not alive.
    pub fn insert<T: Component>(&mut self, entity: Entity, component: T) -> Option<T> {
        if !self.is_alive(entity) {
            return None;
        }
        self.storage_mut::<T>()
            .set(entity.index as usize, component)
    }

    /// Removes and returns `entity`'s `T` component, if it had one (and is alive).
    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        if !self.is_alive(entity) {
            return None;
        }
        self.storage_any_mut::<T>()?.take(entity.index as usize)
    }

    /// Borrows `entity`'s `T` component, if present (and the handle is alive).
    pub fn get<T: Component>(&self, entity: Entity) -> Option<&T> {
        if !self.is_alive(entity) {
            return None;
        }
        self.storage_ref::<T>()?.get(entity.index as usize)
    }

    /// Mutably borrows `entity`'s `T` component, if present (and alive).
    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<&mut T> {
        if !self.is_alive(entity) {
            return None;
        }
        self.storage_any_mut::<T>()?.get_mut(entity.index as usize)
    }

    /// Whether `entity` currently has a `T` component.
    pub fn contains<T: Component>(&self, entity: Entity) -> bool {
        self.get::<T>(entity).is_some()
    }

    /// Iterates every live entity that has a `T`, yielding `(Entity, &T)`.
    ///
    /// Single-component only in v1 - combine with [`get`](World::get) for other
    /// components. Tuple/multi-component queries are deferred until a system
    /// needs one.
    pub fn query<T: Component>(&self) -> impl Iterator<Item = (Entity, &T)> {
        let slots = &self.slots;
        self.storage_ref::<T>()
            .into_iter()
            .flat_map(move |storage| {
                let entries = storage.data.iter().enumerate();
                entries.filter_map(move |(index, slot)| entry_ref(slots, index, slot))
            })
    }

    /// Like [`query`](World::query), yielding `(Entity, &mut T)` for in-place
    /// updates - the common shape of a system.
    pub fn query_mut<T: Component>(&mut self) -> impl Iterator<Item = (Entity, &mut T)> {
        let slots = &self.slots;
        let storage = self
            .storages
            .get_mut(&TypeId::of::<T>())
            .and_then(|s| s.as_any_mut().downcast_mut::<Storage<T>>());
        storage.into_iter().flat_map(move |storage| {
            let entries = storage.data.iter_mut().enumerate();
            entries.filter_map(move |(index, slot)| entry_mut(slots, index, slot))
        })
    }

    /// The `T` storage, creating it on first use.
    fn storage_mut<T: Component>(&mut self) -> &mut Storage<T> {
        self.storages
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Storage::<T>::new()))
            .as_any_mut()
            .downcast_mut::<Storage<T>>()
            .expect("storage keyed by TypeId always holds its own type")
    }

    /// The `T` storage if it exists (does not create one).
    fn storage_ref<T: Component>(&self) -> Option<&Storage<T>> {
        self.storages
            .get(&TypeId::of::<T>())?
            .as_any()
            .downcast_ref::<Storage<T>>()
    }

    /// Mutable `T` storage if it exists (does not create one).
    fn storage_any_mut<T: Component>(&mut self) -> Option<&mut Storage<T>> {
        self.storages
            .get_mut(&TypeId::of::<T>())?
            .as_any_mut()
            .downcast_mut::<Storage<T>>()
    }
}

/// Pairs a present component at `index` with its [`Entity`] handle, or `None`
/// when the slot is empty. The query iterators' per-slot step (kept out of the
/// chains so the closures stay shallow).
fn entry_ref<'a, T>(slots: &[Slot], index: usize, slot: &'a Option<T>) -> Option<(Entity, &'a T)> {
    let component = slot.as_ref()?;
    let entity = Entity {
        index: index as u32,
        generation: slots[index].generation,
    };
    Some((entity, component))
}

/// [`entry_ref`] for `&mut` access - the [`World::query_mut`] per-slot step.
fn entry_mut<'a, T>(
    slots: &[Slot],
    index: usize,
    slot: &'a mut Option<T>,
) -> Option<(Entity, &'a mut T)> {
    let component = slot.as_mut()?;
    let entity = Entity {
        index: index as u32,
        generation: slots[index].generation,
    };
    Some((entity, component))
}

#[cfg(test)]
mod tests;
