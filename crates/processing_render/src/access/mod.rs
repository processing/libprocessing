mod bindings;
mod changes;
mod identity;
mod plan;
mod queued;
mod recorded;

pub use bindings::{Bound, MaterialShader, ShaderBindings};
pub(crate) use changes::wrote;
pub use changes::{Writes, changes};
pub use identity::{AssetOwners, Dependency, ResourceId, carried, uses};
pub(crate) use identity::{disown_buffer, disown_image, own_buffer, own_image};
pub use plan::{
    AccessSet, Plan, close_users, computed, dispatch, edit_material, edit_mesh, in_use, moved,
    plan, prepared_read, read, structural, write,
};
pub use queued::QueuedAccess;
pub(crate) use queued::queue_pass;
pub(crate) use recorded::{
    ClosedUsers, close_readers, close_writers, dependencies_changed, forget_closed_users,
};
pub use recorded::{close_dependencies, close_graphics_users};
