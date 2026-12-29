use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use bevy::platform::collections::hash_map::Entry;
use wesl::syntax::{ModulePath, PathOrigin};

/// A module of a built-in WESL package.
pub struct ShaderModule {
    /// e.g. `processing::mesh`
    pub path: &'static str,
    /// its file, relative to the package root
    pub file: &'static str,
    pub source: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/shader_modules.rs"));

use bevy::{
    asset::{AsAssetId, AssetEventSystems},
    core_pipeline::core_3d::{AlphaMask3d, Opaque3d, Transparent3d},
    ecs::{
        change_detection::Tick,
        system::{
            SystemParamItem,
            lifetimeless::{SRes, SResMut},
        },
    },
    material::{
        MaterialProperties,
        descriptor::RenderPipelineDescriptor,
        key::{ErasedMaterialKey, ErasedMaterialPipelineKey, ErasedMeshPipelineKey},
        specialize::SpecializedMeshPipelineError,
    },
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef},
    pbr::{
        DrawMaterial, EntitiesNeedingSpecialization, MainPassAlphaMaskDrawFunction,
        MainPassOpaqueDrawFunction, MainPassTransparentDrawFunction, MaterialFragmentShader,
        MaterialVertexShader, MeshPipelineKey, PreparedMaterial, RenderMaterialInstance,
        RenderMaterialInstances, base_specialize,
    },
    prelude::*,
    reflect::{PartialReflect, ReflectMut, ReflectRef, structs::Struct},
    render::{
        Extract, RenderApp, RenderStartup,
        camera::{DirtySpecializationSystems, DirtySpecializations},
        erased_render_asset::{ErasedRenderAsset, ErasedRenderAssetPlugin, PrepareAssetError},
        material_bind_groups::{
            MaterialBindGroupAllocator, MaterialBindGroupAllocators, RenderMaterialBindings,
        },
        render_asset::RenderAssets,
        render_phase::DrawFunctions,
        render_resource::{
            BindGroupBuilder, BindGroupLayoutDescriptor, BlendState, Face, OwnedBindingResource,
            UnpreparedBindingResource,
        },
        renderer::RenderDevice,
        storage::GpuShaderBuffer,
        sync_world::MainEntity,
        texture::GpuImage,
    },
};

use bevy_naga_reflect::dynamic_shader::DynamicShader;

use bevy::shader::Shader as ShaderAsset;

use crate::render::material::{Depth, MaterialHandle, SOLID};
use crate::shader_value::ShaderValue;
use processing_core::config::Config;
use processing_core::error::{ProcessingError, Result};

#[derive(Clone, Hash, PartialEq)]
struct CustomMaterialKey {
    shader: AssetId<ShaderAsset>,
    blend_state: Option<BlendState>,
    double_sided: Option<bool>,
    depth_write: Option<bool>,
    depth_test: Option<bool>,
    instance_fill: bool,
    vertex_inputs: u32,
}

/// The mesh attribute bevy binds at each vertex input location.
fn vertex_attributes() -> [MeshVertexAttribute; 8] {
    [
        Mesh::ATTRIBUTE_POSITION,
        Mesh::ATTRIBUTE_NORMAL,
        Mesh::ATTRIBUTE_UV_0,
        Mesh::ATTRIBUTE_UV_1,
        Mesh::ATTRIBUTE_TANGENT,
        Mesh::ATTRIBUTE_COLOR,
        Mesh::ATTRIBUTE_JOINT_INDEX,
        Mesh::ATTRIBUTE_JOINT_WEIGHT,
    ]
}

fn specialize(
    _pipeline: &dyn Any,
    descriptor: &mut RenderPipelineDescriptor,
    layout: &MeshVertexBufferLayoutRef,
    pipeline_key: ErasedMaterialPipelineKey,
) -> std::result::Result<(), SpecializedMeshPipelineError> {
    // the first argument is bevy's `MaterialPipeline`; the material key rides in the pipeline key
    let key: CustomMaterialKey = pipeline_key.material_key.to_key();
    crate::material::apply_pipeline_state(
        descriptor,
        key.blend_state,
        key.depth_write,
        key.depth_test,
    );
    // two-sided unless asked otherwise, like every other material
    descriptor.primitive.cull_mode = match key.double_sided {
        Some(false) => Some(Face::Back),
        _ => None,
    };
    if key.instance_fill {
        descriptor.vertex.shader_defs.push("INSTANCE_FILL".into());
    }
    // both stages have a uv and a color whether or not the mesh has them
    if !layout.0.contains(Mesh::ATTRIBUTE_COLOR) {
        crate::material::output_missing_colors(descriptor);
    }
    if !layout.0.contains(Mesh::ATTRIBUTE_UV_0) {
        crate::material::output_missing_uvs(descriptor);
    }
    if !crate::material::uses_processing_vertex(descriptor) {
        // the mesh must have every attribute the vertex stage cannot do without
        let read: Vec<_> = vertex_attributes()
            .into_iter()
            .enumerate()
            .filter(|(location, _)| key.vertex_inputs & (1 << location) != 0)
            .map(|(location, attribute)| attribute.at_shader_location(location as u32))
            .collect();
        layout.0.get_layout(&read)?;
    }
    Ok(())
}

#[derive(Asset, TypePath, Clone)]
pub struct CustomMaterial {
    pub shader: DynamicShader,
    /// the source, which bevy compiles for each pipeline
    pub shader_handle: Handle<ShaderAsset>,
    /// the shader compiled on its own, which a file reload replaces
    pub compiled: AssetId<ShaderAsset>,
    pub has_vertex: bool,
    pub has_fragment: bool,
    /// the vertex input locations the vertex stage cannot do without, as bits
    pub vertex_inputs: u32,
    pub blend_state: Option<BlendState>,
    /// no blend mode of its own, so it follows the current one when drawn
    pub inherit_blend: bool,
    pub mask: Option<f32>,
    pub alpha_mode: AlphaMode,
    pub double_sided: Option<bool>,
    pub depth_write: Option<bool>,
    pub depth_test: Option<bool>,
    /// the fill is the sRGB8 RGBA color packed in each instance's `MeshTag`
    pub instance_fill: bool,
}

/// How a draw needs a material to differ from the one the sketch made.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct VariantKey {
    pub blend_state: Option<BlendState>,
    pub instance_fill: bool,
    pub depth: Depth,
}

/// Copies of materials for the draws that need them changed, kept in step with the originals.
#[derive(Resource)]
pub(crate) struct Variants<A: Asset> {
    /// each variant with when its original was last edited, as of the copy
    variants: HashMap<(AssetId<A>, VariantKey), (Handle<A>, Tick)>,
}

pub(crate) type CustomVariants = Variants<CustomMaterial>;

impl<A: Asset> Default for Variants<A> {
    fn default() -> Self {
        Self {
            variants: HashMap::new(),
        }
    }
}

impl<A: Asset + Clone> Variants<A> {
    /// Starts a flush: drops the variants of materials that are gone.
    pub(crate) fn begin(&mut self, materials: &Assets<A>) {
        self.variants
            .retain(|(original, _), _| materials.contains(*original));
    }

    /// The variant of `original` for `key`, copied again when `edited` has moved on.
    pub(crate) fn get(
        &mut self,
        materials: &mut Assets<A>,
        original: &Handle<A>,
        key: VariantKey,
        edited: Tick,
        apply: impl Fn(&mut A, VariantKey),
    ) -> Option<Handle<A>> {
        let make = |source: &A| {
            let mut variant = source.clone();
            apply(&mut variant, key);
            variant
        };
        let source = materials.get(original)?;
        match self.variants.get_mut(&(original.id(), key)) {
            Some((handle, synced)) => {
                if *synced != edited {
                    let variant = make(source);
                    if let Some(mut stale) = materials.get_mut(handle.id()) {
                        *stale = variant;
                    }
                    *synced = edited;
                }
                Some(handle.clone())
            }
            None => {
                let handle = materials.add(make(source));
                self.variants
                    .insert((original.id(), key), (handle.clone(), edited));
                Some(handle)
            }
        }
    }
}

impl CustomMaterial {
    /// Makes this the variant a draw asked for.
    pub(crate) fn apply_variant(&mut self, key: VariantKey) {
        if key.blend_state.is_some() {
            self.blend_state = key.blend_state;
        }
        self.instance_fill = key.instance_fill;
        let sorted = key.depth.apply(&mut self.depth_test, &mut self.depth_write);
        // a blend equation puts the material in the sorted phase
        if sorted && self.alpha_mode == AlphaMode::Opaque {
            self.blend_state.get_or_insert(SOLID);
        }
    }
}

#[derive(Component)]
#[require(crate::access::Writes)]
pub struct Shader {
    pub module: naga::Module,
    pub shader_handle: Handle<ShaderAsset>,
    /// the source, which bevy compiles for each pipeline a material needs
    pub material_handle: Handle<ShaderAsset>,
    /// the vertex input locations the vertex stage cannot do without, as bits
    pub vertex_inputs: u32,
}

pub const STAGE_VERTEX: u32 = 1;
pub const STAGE_FRAGMENT: u32 = 2;
pub const STAGE_COMPUTE: u32 = 4;

impl Shader {
    /// The stages the shader has an entry point for, as `STAGE_*` bits.
    pub fn stages(&self) -> u32 {
        self.module.entry_points.iter().fold(0, |stages, entry| {
            stages
                | match entry.stage {
                    naga::ShaderStage::Vertex => STAGE_VERTEX,
                    naga::ShaderStage::Fragment => STAGE_FRAGMENT,
                    naga::ShaderStage::Compute => STAGE_COMPUTE,
                    _ => 0,
                }
        })
    }
}

/// A compiled shader and the file it was loaded from, kept so edits to the file reload it.
struct ShaderFile {
    file: Handle<ShaderAsset>,
    source: String,
    compiled: AssetId<ShaderAsset>,
}

#[derive(Resource, Default)]
struct ShaderFiles(Vec<ShaderFile>);

#[derive(Component, Clone)]
pub struct CustomMaterial3d(pub Handle<CustomMaterial>);

impl AsAssetId for CustomMaterial3d {
    type Asset = CustomMaterial;
    fn as_asset_id(&self) -> AssetId<Self::Asset> {
        self.0.id()
    }
}

/// The module a shader being compiled is.
const ENTRY: &str = "sketch::shader";

/// The modules a shader can import, by path (`processing::mesh`).
pub(crate) type ModuleSources = HashMap<String, Cow<'static, str>>;

/// The built-in packages' modules.
fn package_modules() -> impl Iterator<Item = &'static ShaderModule> {
    PROCESSING.iter().chain(LYGIA)
}

/// Resolves the shader being compiled, the built-in packages and bevy's own modules.
struct ProcessingResolver<'a> {
    entry_source: &'a str,
    /// bevy's shader modules
    engine: &'a ModuleSources,
    /// the virtual `constants` module
    constants: &'a str,
}

/// `package::module::item` for a module path, naming the package wesl imported it into.
fn module_name(path: &ModulePath) -> Option<String> {
    let PathOrigin::Package(package) = &path.origin else {
        return None;
    };
    // a cross-package import arrives as a synthetic "parent/child" origin
    let package = package.rsplit('/').next().unwrap();
    Some(
        std::iter::once(package)
            .chain(path.components.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("::"),
    )
}

impl wesl::Resolver for ProcessingResolver<'_> {
    fn resolve_source<'a>(
        &'a self,
        path: &ModulePath,
    ) -> std::result::Result<Cow<'a, str>, wesl::error::ResolveError> {
        let not_found = || {
            wesl::error::ResolveError::ModuleNotFound(
                path.clone(),
                format!("unknown module: {path}"),
            )
        };
        let name = module_name(path).ok_or_else(not_found)?;
        if name == ENTRY {
            return Ok(Cow::Borrowed(self.entry_source));
        }
        if name == "constants" {
            return Ok(Cow::Borrowed(self.constants));
        }
        if let Some(module) = package_modules().find(|module| module.path == name) {
            return Ok(Cow::Borrowed(module.source));
        }
        self.engine
            .get(&name)
            .map(|source| Cow::Borrowed(source.as_ref()))
            .ok_or_else(not_found)
    }

    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        match &path.origin {
            PathOrigin::Package(package) if package.contains('/') => ModulePath {
                origin: PathOrigin::Package(package.rsplit('/').next().unwrap().to_string()),
                components: path.components.clone(),
            },
            _ => path.clone(),
        }
    }
}

// wgsl-analyzer rejects lygia's own `unstable_2025` edition.
const PACKAGE_MANIFEST: &str = "edition = \"2026_pre\"\nroot = \".\"\n";

/// A built-in WESL package as source files, for editor tooling to resolve imports against.
pub struct ShaderPackage {
    pub name: &'static str,
    /// `(path relative to the package root, contents)`
    pub files: Vec<(String, Cow<'static, str>)>,
}

/// An error's message followed by the messages of what caused it.
fn with_causes(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        message += &format!(": {error}");
        cause = error.source();
    }
    message
}

/// The package a module belongs to.
fn package_of(module: &ShaderModule) -> &'static str {
    module.path.split("::").next().unwrap()
}

/// The WESL packages every shader can import, exactly as the runtime resolves them: ours,
/// and the bevy ones ours import.
pub fn shader_packages() -> Vec<ShaderPackage> {
    let modules = || package_modules().chain(ENGINE);
    let mut names: Vec<&'static str> = Vec::new();
    for module in modules() {
        if !names.contains(&package_of(module)) {
            names.push(package_of(module));
        }
    }
    names
        .iter()
        .map(|&name| {
            let own = || modules().filter(move |module| package_of(module) == name);
            // the sibling packages this one imports
            let dependencies: String = names
                .iter()
                .filter(|&&other| {
                    other != name && own().any(|m| m.source.contains(&format!("{other}::")))
                })
                .map(|other| format!("{other} = {{ path = \"../{other}\" }}\n"))
                .collect();
            let mut manifest = PACKAGE_MANIFEST.to_string();
            if !dependencies.is_empty() {
                manifest += "\n[dependencies]\n";
                manifest += &dependencies;
            }
            let mut files = vec![("wesl.toml".to_string(), Cow::Owned(manifest))];
            // a package with no root module still has the file
            if own().all(|module| module.file != "package.wesl") {
                files.push(("package.wesl".to_string(), Cow::Borrowed("")));
            }
            if name == "lygia" {
                let license = include_str!("../../../../lygia/LICENSE.md");
                files.push(("LICENSE.md".to_string(), Cow::Borrowed(license)));
            }
            files.extend(own().map(|m| (m.file.to_string(), Cow::Borrowed(m.source))));
            ShaderPackage { name, files }
        })
        .collect()
}

/// The shader defs a mesh draw has, for compiling a shader outside a pipeline.
const MESH_FEATURES: [&str; 7] = [
    "VERTEX_POSITIONS",
    "VERTEX_NORMALS",
    "VERTEX_UVS",
    "VERTEX_UVS_A",
    "VERTEX_COLORS",
    "VERTEX_OUTPUT_INSTANCE_INDEX",
    "INSTANCE_FILL",
];

/// Compiles a shader to WGSL on its own, as its uniforms are reflected from.
pub(crate) fn compile_shader_with_features(
    source: &str,
    features: &[(&str, bool)],
    engine: &ModuleSources,
) -> Result<(String, naga::Module)> {
    let resolver = ProcessingResolver {
        entry_source: source,
        engine,
        constants: "const MATERIAL_BIND_GROUP = 3;\n",
    };
    let (package, module) = ENTRY.split_once("::").unwrap();
    let module_path = ModulePath::new(
        PathOrigin::Package(package.to_string()),
        vec![module.to_string()],
    );
    let mut options = wesl::CompileOptions {
        // only what the shader reaches is loaded, but its own uniforms are all kept
        strip: true,
        keep_main: true,
        // naga validates the result
        validate: false,
        visibility: false,
        ..Default::default()
    };
    let defaults = MESH_FEATURES.iter().map(|name| (*name, true));
    for (name, enabled) in defaults.chain(features.iter().copied()) {
        options
            .features
            .flags
            .insert(name.to_string(), enabled.into());
    }
    let compiled = wesl::compile(&module_path, &options, &resolver)
        .map_err(|e| ProcessingError::ShaderCompilationError(e.to_string()))?;
    let wgsl = compiled.to_string();
    let module = naga::front::wgsl::parse_str(&wgsl)
        .map_err(|e| ProcessingError::ShaderCompilationError(e.to_string()))?;
    Ok((wgsl, module))
}

/// The modules bevy has registered, for compiling a shader outside a pipeline.
pub(crate) fn engine_modules(shaders: &Assets<ShaderAsset>) -> ModuleSources {
    shaders
        .iter()
        .filter_map(|(_, shader)| match (&shader.import_path, &shader.source) {
            (bevy::shader::ShaderImport::Custom(name), bevy::shader::Source::Wesl(source)) => {
                Some((name.clone(), source.clone()))
            }
            _ => None,
        })
        .collect()
}

/// Registers the built-in packages with bevy, so any shader it compiles can import them.
fn register_packages(shaders: &mut Assets<ShaderAsset>) -> Vec<Handle<ShaderAsset>> {
    package_modules()
        .map(|module| {
            // an embedded path makes the module importable as `package::module`
            let path = format!("embedded://{}.wesl", module.path.replace("::", "/"));
            shaders.add(ShaderAsset::from_wesl(module.source, path))
        })
        .collect()
}

/// Keeps the built-in packages registered.
#[derive(Resource)]
struct PackageShaders(
    #[expect(dead_code, reason = "held to keep the assets alive")] Vec<Handle<ShaderAsset>>,
);

/// A shader compiled on its own, with the source bevy compiles per pipeline.
struct Compiled {
    source: String,
    features: Vec<(String, bool)>,
    wgsl: String,
    module: naga::Module,
    vertex_inputs: u32,
}

/// The features a mesh with no uv or color attribute is drawn under.
const MISSING_FEATURES: [(&str, bool); 2] =
    [("MESH_UVS_MISSING", true), ("MESH_COLORS_MISSING", true)];

impl Compiled {
    fn new(source: &str, features: &[(&str, bool)], shaders: &Assets<ShaderAsset>) -> Result<Self> {
        let engine = engine_modules(shaders);
        let (wgsl, module) = compile_shader_with_features(source, features, &engine)?;
        check_stages(&module)?;
        check_bindings(&module)?;
        // what the vertex stage still reads when `processing::mesh` defaults all it can
        let vertex_inputs = if has_stage(&module, naga::ShaderStage::Vertex) {
            let features: Vec<_> = features.iter().copied().chain(MISSING_FEATURES).collect();
            let (_, module) = compile_shader_with_features(source, &features, &engine)?;
            stage_locations(&module, naga::ShaderStage::Vertex, false)
        } else {
            0
        };
        Ok(Self {
            vertex_inputs,
            source: source.to_string(),
            features: features
                .iter()
                .map(|(name, enabled)| (name.to_string(), *enabled))
                .collect(),
            wgsl,
            module,
        })
    }

    fn add(self, shaders: &mut Assets<ShaderAsset>) -> Shader {
        let shader_handle = shaders.add(ShaderAsset::from_wgsl(self.wgsl, "custom_material"));
        // a module of its own, named after the asset
        let AssetId::Index { index, .. } = shader_handle.id() else {
            unreachable!("an added asset has an index id");
        };
        let path = format!("embedded://sketch/shader_{}.wesl", index.to_bits());
        let mut material = ShaderAsset::from_wesl(self.source, path);
        material.shader_defs = self
            .features
            .into_iter()
            .map(|(name, enabled)| bevy::shader::ShaderDefVal::Bool(name.into(), enabled))
            .collect();
        Shader {
            module: self.module,
            shader_handle,
            material_handle: shaders.add(material),
            vertex_inputs: self.vertex_inputs,
        }
    }
}

/// The locations a stage reads or writes, as bits.
fn stage_locations(module: &naga::Module, stage: naga::ShaderStage, outputs: bool) -> u32 {
    let Some(entry) = module.entry_points.iter().find(|ep| ep.stage == stage) else {
        return 0;
    };
    let mut bits = 0;
    let mut add = |ty: naga::Handle<naga::Type>, binding: &Option<naga::Binding>| {
        if let Some(naga::Binding::Location { location, .. }) = binding {
            bits |= 1 << location;
        }
        if let naga::TypeInner::Struct { members, .. } = &module.types[ty].inner {
            for member in members {
                if let Some(naga::Binding::Location { location, .. }) = &member.binding {
                    bits |= 1 << location;
                }
            }
        }
    };
    if outputs {
        if let Some(result) = &entry.function.result {
            add(result.ty, &result.binding);
        }
    } else {
        for argument in &entry.function.arguments {
            add(argument.ty, &argument.binding);
        }
    }
    bits
}

/// The built-in fragment stage reads the vertex color.
const COLOR_LOCATION: u32 = 5;

/// A shader with no fragment stage is paired with the built-in one.
fn check_stages(module: &naga::Module) -> Result<()> {
    let vertex_only = has_stage(module, naga::ShaderStage::Vertex)
        && !has_stage(module, naga::ShaderStage::Fragment);
    let outputs = stage_locations(module, naga::ShaderStage::Vertex, true);
    if vertex_only && outputs & (1 << COLOR_LOCATION) == 0 {
        return Err(ProcessingError::ShaderCompilationError(
            "a shader with no fragment stage must output a color at @location(5)".to_string(),
        ));
    }
    Ok(())
}

pub fn create_shader(
    In(source): In<String>,
    mut commands: Commands,
    mut shaders: ResMut<Assets<ShaderAsset>>,
) -> Result<Entity> {
    let shader = Compiled::new(&source, &[], &shaders)?.add(&mut shaders);
    Ok(commands.spawn(shader).id())
}

pub fn create_shader_with_features(
    In((source, features)): In<(String, Vec<(String, bool)>)>,
    mut commands: Commands,
    mut shaders: ResMut<Assets<ShaderAsset>>,
) -> Result<Entity> {
    let feats: Vec<(&str, bool)> = features.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let shader = Compiled::new(&source, &feats, &shaders)?.add(&mut shaders);
    Ok(commands.spawn(shader).id())
}

pub fn load_shader(In(path): In<String>, world: &mut World) -> Result<Entity> {
    use bevy::asset::{LoadState, handle_internal_asset_events, io::embedded::GetAssetServer};
    use bevy::ecs::system::RunSystemOnce;

    let asset_path = crate::asset::asset_path(world.resource::<Config>(), &path);

    let handle: Handle<ShaderAsset> = world.get_asset_server().load(asset_path);

    while let LoadState::Loading = world.get_asset_server().load_state(&handle) {
        world.run_system_once(handle_internal_asset_events).unwrap();
    }

    let source = shader_file_source(world.resource::<Assets<ShaderAsset>>(), handle.id())?;
    let mut shaders = world.resource_mut::<Assets<ShaderAsset>>();
    let shader = Compiled::new(&source, &[], &shaders)?.add(&mut shaders);

    world
        .get_resource_or_insert_with(ShaderFiles::default)
        .0
        .push(ShaderFile {
            file: handle,
            source,
            compiled: shader.shader_handle.id(),
        });

    Ok(world.spawn(shader).id())
}

fn shader_file_source(shaders: &Assets<ShaderAsset>, id: AssetId<ShaderAsset>) -> Result<String> {
    let shader = shaders.get(id).ok_or(ProcessingError::ShaderNotFound)?;
    match &shader.source {
        bevy::shader::Source::Wesl(s) | bevy::shader::Source::Wgsl(s) => Ok(s.to_string()),
        _ => Err(ProcessingError::ShaderCompilationError(
            "Unsupported shader source format".to_string(),
        )),
    }
}

fn has_stage(module: &naga::Module, stage: naga::ShaderStage) -> bool {
    module.entry_points.iter().any(|ep| ep.stage == stage)
}

/// Recompiles shaders loaded from a file when that file changes.
fn reload_shaders(
    mut events: MessageReader<AssetEvent<ShaderAsset>>,
    mut files: ResMut<ShaderFiles>,
    mut programs: Query<(&mut Shader, &mut crate::access::Writes)>,
    mut shaders: ResMut<Assets<ShaderAsset>>,
    mut materials: ResMut<Assets<CustomMaterial>>,
    mut handles: Query<&mut MaterialHandle>,
) {
    // forget compiled shaders nothing uses any more
    files.0.retain(|f| shaders.contains(f.compiled));

    for event in events.read() {
        // a reloaded file reports as loaded again, not always as modified
        let (AssetEvent::Modified { id } | AssetEvent::LoadedWithDependencies { id }) = event
        else {
            continue;
        };
        for entry in files.0.iter_mut().filter(|f| f.file.id() == *id) {
            let Ok(source) = shader_file_source(&shaders, *id) else {
                continue;
            };
            if source == entry.source {
                continue;
            }
            let compiled = Compiled::new(&source, &[], &shaders);
            entry.source = source;
            let compiled = match compiled {
                Ok(compiled) => compiled,
                Err(e) => {
                    // keep rendering the last version that compiled
                    error!("shader reload failed: {e}");
                    continue;
                }
            };
            // a new asset, not an in-place swap: pipelines built for the old
            // bindings would otherwise be recompiled against the new shader
            let new = compiled.add(&mut shaders);
            let module = new.module.clone();
            let compiled = new.shader_handle.id();
            let old = std::mem::replace(&mut entry.compiled, compiled);

            for (mut program, mut writes) in &mut programs {
                if program.shader_handle.id() == old {
                    program.module = module.clone();
                    program.shader_handle = new.shader_handle.clone();
                    program.material_handle = new.material_handle.clone();
                    program.vertex_inputs = new.vertex_inputs;
                    writes.0 += 1;
                }
            }

            let using: Vec<_> = materials
                .iter()
                .filter(|(_, m)| m.compiled == old)
                .map(|(id, _)| id)
                .collect();
            for mut handle in &mut handles {
                if using.iter().any(|id| handle.0.id() == id.untyped()) {
                    handle.set_changed();
                }
            }
            for material_id in using {
                let Some(mut material) = materials.get_mut(material_id) else {
                    continue;
                };
                let Ok(mut shader) = DynamicShader::new(module.clone()) else {
                    continue;
                };
                init_material_fields(&mut shader);
                // carry over every value whose uniform survived the edit
                for i in 0..material.shader.field_len() {
                    if let Some(name) = material.shader.name_at(i)
                        && let Some(old) = material.shader.field_at(i)
                        && let Some(new) = shader.field_mut(name)
                    {
                        let _ = new.try_apply(old);
                    }
                }
                material.shader = shader;
                apply_mask(&mut material);
                material.shader_handle = new.material_handle.clone();
                material.compiled = compiled;
                material.has_vertex = has_stage(&module, naga::ShaderStage::Vertex);
                material.has_fragment = has_stage(&module, naga::ShaderStage::Fragment);
                material.vertex_inputs = new.vertex_inputs;
            }
        }
    }
}

pub fn destroy_shader(In(entity): In<Entity>, mut commands: Commands) -> Result<()> {
    commands.entity(entity).despawn();
    Ok(())
}

/// The bind group a material's own parameters live in.
const MATERIAL_GROUP: u32 = 3;

/// Material bindings from here up are the engine's; a sketch's shader declares its own below.
pub(crate) const ENGINE_BINDINGS: u32 = 100;

/// Where `processing::material` declares the mask cutoff; 100 and 101 are the particle buffers.
const MASK_CUTOFF_BINDING: u32 = ENGINE_BINDINGS + 2;

/// A shader's own material bindings stay below the engine's.
fn check_bindings(module: &naga::Module) -> Result<()> {
    for (_, variable) in module.global_variables.iter() {
        let Some(binding) = &variable.binding else {
            continue;
        };
        if binding.group != MATERIAL_GROUP || binding.binding < ENGINE_BINDINGS {
            continue;
        }
        let name = variable.name.as_deref().unwrap_or_default();
        // what a built-in module declares arrives under its package's name
        if !name.starts_with("processing_") {
            return Err(ProcessingError::ShaderCompilationError(format!(
                "`{name}` is at @binding({}); a material's own bindings are below {ENGINE_BINDINGS}",
                binding.binding
            )));
        }
    }
    Ok(())
}

/// Writes the material's mask where a shader that imports `processing::material` reads it.
pub(crate) fn apply_mask(material: &mut CustomMaterial) {
    let name = material
        .shader
        .reflection()
        .parameters()
        .find(|p| p.group() == MATERIAL_GROUP && p.binding() == MASK_CUTOFF_BINDING)
        .and_then(|p| p.name().map(str::to_string));
    if let Some(name) = name {
        let _ = apply_reflect_field(&mut material.shader, &name, &material.mask.unwrap_or(0.0));
    }
}

/// Gives the material's parameters their defaults; the engine's bindings are not its to set.
fn init_material_fields(shader: &mut DynamicShader) {
    let names: Vec<String> = shader
        .reflection()
        .parameters()
        .filter(|p| p.group() == MATERIAL_GROUP)
        .filter_map(|p| p.name().map(str::to_string))
        .collect();
    for name in names {
        shader.field_mut(&name);
    }
}

pub fn create_custom(
    In(shader_entity): In<Entity>,
    mut commands: Commands,
    shader_programs: Query<&Shader>,
    mut custom_materials: ResMut<Assets<CustomMaterial>>,
) -> Result<Entity> {
    let program = shader_programs
        .get(shader_entity)
        .map_err(|_| ProcessingError::ShaderNotFound)?;

    let has_vertex = has_stage(&program.module, naga::ShaderStage::Vertex);
    let has_fragment = has_stage(&program.module, naga::ShaderStage::Fragment);

    let mut shader = DynamicShader::new(program.module.clone())
        .map_err(|e| ProcessingError::ShaderCompilationError(with_causes(&e)))?;
    init_material_fields(&mut shader);

    let material = CustomMaterial {
        shader,
        shader_handle: program.material_handle.clone(),
        compiled: program.shader_handle.id(),
        has_vertex,
        has_fragment,
        vertex_inputs: program.vertex_inputs,
        blend_state: None,
        inherit_blend: true,
        mask: None,
        alpha_mode: AlphaMode::Opaque,
        double_sided: None,
        depth_write: None,
        depth_test: None,
        instance_fill: true,
    };
    let handle = custom_materials.add(material);
    Ok(commands.spawn(MaterialHandle(handle.untyped())).id())
}

pub(crate) struct FieldPath {
    param: String,
    field: Option<String>,
}

impl FieldPath {
    pub(crate) fn param(&self) -> &str {
        &self.param
    }
}

/// `name` is a parameter field, or `struct.field`.
pub(crate) fn field_path(shader: &mut DynamicShader, name: &str) -> Result<FieldPath> {
    if shader.field_mut(name).is_some() {
        return Ok(FieldPath {
            param: name.to_string(),
            field: None,
        });
    }
    let (param, field) = match name.split_once('.') {
        Some((param, field)) => (param.to_string(), field),
        None => {
            let params = params_containing_field(shader, name);
            if params.len() > 1 {
                return Err(ProcessingError::InvalidArgument(format!(
                    "`{name}` is a field of {}; name one, e.g. `{}.{name}`",
                    params.join(" and "),
                    params[0],
                )));
            }
            let Some(param) = params.into_iter().next() else {
                return Err(ProcessingError::UnknownShaderProperty(name.to_string()));
            };
            (param, name)
        }
    };
    let path = FieldPath {
        param,
        field: Some(field.to_string()),
    };
    if field_at(shader, &path).is_none() {
        return Err(ProcessingError::UnknownShaderProperty(name.to_string()));
    }
    Ok(path)
}

pub(crate) fn field_at<'a>(
    shader: &'a mut DynamicShader,
    path: &FieldPath,
) -> Option<&'a mut dyn PartialReflect> {
    let param = shader.field_mut(&path.param)?;
    match &path.field {
        None => Some(param),
        Some(field) => match param.reflect_mut() {
            ReflectMut::Struct(s) => s.field_mut(field),
            _ => None,
        },
    }
}

pub(crate) fn checked_value(
    shader: &mut DynamicShader,
    path: &FieldPath,
    value: &dyn PartialReflect,
) -> Result<Box<dyn PartialReflect>> {
    let target = field_at(shader, path)
        .ok_or_else(|| ProcessingError::UnknownShaderProperty(path.param.clone()))?;
    let coerced = coerce_numeric(target, value);
    let value = coerced.as_deref().unwrap_or(value);
    let mismatch = || {
        let name = match &path.field {
            Some(field) => format!("{}.{field}", path.param),
            None => path.param.clone(),
        };
        ProcessingError::InvalidArgument(format!(
            "`{name}` is a {}, which can't take a {}",
            target.reflect_type_path(),
            value.reflect_type_path(),
        ))
    };
    if let (Some(expected), Some(given)) = (
        target.get_represented_type_info(),
        value.get_represented_type_info(),
    ) && expected.type_id() != given.type_id()
    {
        return Err(mismatch());
    }
    let mut checked = target
        .reflect_clone()
        .map(|clone| clone.into_partial_reflect())
        .or_else(|_| target.to_dynamic())
        .map_err(|_| mismatch())?;
    checked.try_apply(value).map_err(|_| mismatch())?;
    Ok(checked)
}

pub(crate) fn apply_reflect_field(
    shader: &mut DynamicShader,
    name: &str,
    value: &dyn PartialReflect,
) -> Result<()> {
    let path = field_path(shader, name)?;
    let value = checked_value(shader, &path, value)?;
    if let Some(field) = field_at(shader, &path) {
        field.apply(&*value);
    }
    Ok(())
}

fn coerce_numeric(
    target: &dyn PartialReflect,
    value: &dyn PartialReflect,
) -> Option<Box<dyn PartialReflect>> {
    fn scalar_f32(v: &dyn PartialReflect) -> Option<f32> {
        if let Some(x) = v.try_downcast_ref::<f32>() {
            Some(*x)
        } else if let Some(x) = v.try_downcast_ref::<i32>() {
            Some(*x as f32)
        } else {
            v.try_downcast_ref::<u32>().map(|x| *x as f32)
        }
    }
    fn scalar_i32(v: &dyn PartialReflect) -> Option<i32> {
        if let Some(x) = v.try_downcast_ref::<i32>() {
            Some(*x)
        } else if let Some(x) = v.try_downcast_ref::<u32>() {
            Some(*x as i32)
        } else {
            v.try_downcast_ref::<f32>().map(|x| *x as i32)
        }
    }
    fn scalar_u32(v: &dyn PartialReflect) -> Option<u32> {
        if let Some(x) = v.try_downcast_ref::<u32>() {
            Some(*x)
        } else if let Some(x) = v.try_downcast_ref::<i32>() {
            Some(*x as u32)
        } else {
            v.try_downcast_ref::<f32>().map(|x| *x as u32)
        }
    }
    fn comps<const N: usize>(v: &dyn PartialReflect) -> Option<[f64; N]> {
        macro_rules! from {
            ($ty:ty) => {
                if let Some(x) = v.try_downcast_ref::<$ty>() {
                    let a = x.to_array();
                    let mut out = [0f64; N];
                    for i in 0..N {
                        out[i] = a[i] as f64;
                    }
                    return Some(out);
                }
            };
        }
        match N {
            2 => {
                from!(Vec2);
                from!(IVec2);
                from!(UVec2);
            }
            3 => {
                from!(Vec3);
                from!(IVec3);
                from!(UVec3);
            }
            4 => {
                from!(Vec4);
                from!(IVec4);
                from!(UVec4);
            }
            _ => {}
        }
        None
    }

    if target.try_downcast_ref::<f32>().is_some() {
        return scalar_f32(value).map(|x| Box::new(x) as Box<dyn PartialReflect>);
    }
    if target.try_downcast_ref::<i32>().is_some() {
        return scalar_i32(value).map(|x| Box::new(x) as Box<dyn PartialReflect>);
    }
    if target.try_downcast_ref::<u32>().is_some() {
        return scalar_u32(value).map(|x| Box::new(x) as Box<dyn PartialReflect>);
    }
    if target.try_downcast_ref::<Vec2>().is_some() {
        return comps::<2>(value)
            .map(|c| Box::new(Vec2::new(c[0] as f32, c[1] as f32)) as Box<dyn PartialReflect>);
    }
    if target.try_downcast_ref::<IVec2>().is_some() {
        return comps::<2>(value)
            .map(|c| Box::new(IVec2::new(c[0] as i32, c[1] as i32)) as Box<dyn PartialReflect>);
    }
    if target.try_downcast_ref::<UVec2>().is_some() {
        return comps::<2>(value)
            .map(|c| Box::new(UVec2::new(c[0] as u32, c[1] as u32)) as Box<dyn PartialReflect>);
    }
    if target.try_downcast_ref::<Vec3>().is_some() {
        return comps::<3>(value).map(|c| {
            Box::new(Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)) as Box<dyn PartialReflect>
        });
    }
    if target.try_downcast_ref::<IVec3>().is_some() {
        return comps::<3>(value).map(|c| {
            Box::new(IVec3::new(c[0] as i32, c[1] as i32, c[2] as i32)) as Box<dyn PartialReflect>
        });
    }
    if target.try_downcast_ref::<UVec3>().is_some() {
        return comps::<3>(value).map(|c| {
            Box::new(UVec3::new(c[0] as u32, c[1] as u32, c[2] as u32)) as Box<dyn PartialReflect>
        });
    }
    if target.try_downcast_ref::<Vec4>().is_some() {
        return comps::<4>(value).map(|c| {
            Box::new(Vec4::new(
                c[0] as f32,
                c[1] as f32,
                c[2] as f32,
                c[3] as f32,
            )) as Box<dyn PartialReflect>
        });
    }
    if target.try_downcast_ref::<IVec4>().is_some() {
        return comps::<4>(value).map(|c| {
            Box::new(IVec4::new(
                c[0] as i32,
                c[1] as i32,
                c[2] as i32,
                c[3] as i32,
            )) as Box<dyn PartialReflect>
        });
    }
    if target.try_downcast_ref::<UVec4>().is_some() {
        return comps::<4>(value).map(|c| {
            Box::new(UVec4::new(
                c[0] as u32,
                c[1] as u32,
                c[2] as u32,
                c[3] as u32,
            )) as Box<dyn PartialReflect>
        });
    }
    None
}

pub(crate) fn shader_value_to_reflect(value: &ShaderValue) -> Result<Box<dyn PartialReflect>> {
    Ok(match value {
        ShaderValue::Float(v) => Box::new(*v),
        ShaderValue::Float2(v) => Box::new(Vec2::from_array(*v)),
        ShaderValue::Float3(v) => Box::new(Vec3::from_array(*v)),
        ShaderValue::Float4(v) => Box::new(Vec4::from_array(*v)),
        ShaderValue::Int(v) => Box::new(*v),
        ShaderValue::Int2(v) => Box::new(IVec2::from_array(*v)),
        ShaderValue::Int3(v) => Box::new(IVec3::from_array(*v)),
        ShaderValue::Int4(v) => Box::new(IVec4::from_array(*v)),
        ShaderValue::UInt(v) => Box::new(*v),
        ShaderValue::UInt2(v) => Box::new(UVec2::from_array(*v)),
        ShaderValue::UInt3(v) => Box::new(UVec3::from_array(*v)),
        ShaderValue::UInt4(v) => Box::new(UVec4::from_array(*v)),
        ShaderValue::Mat4(v) => Box::new(Mat4::from_cols_array(v)),
        ShaderValue::Color(c) => Box::new(Vec4::from_array(c.to_linear().to_f32_array())),
        ShaderValue::Texture(_)
        | ShaderValue::Buffer(_)
        | ShaderValue::MeshAttribute(..)
        | ShaderValue::MeshIndex(_)
        | ShaderValue::Grid(_) => {
            return Err(ProcessingError::InvalidArgument(
                "Texture/Buffer/Mesh*/Grid must be bound via set_property, not as a uniform value"
                    .to_string(),
            ));
        }
    })
}

pub(crate) fn find_param_containing_field(
    shader: &DynamicShader,
    field_name: &str,
) -> Option<String> {
    params_containing_field(shader, field_name)
        .into_iter()
        .next()
}

fn params_containing_field(shader: &DynamicShader, field_name: &str) -> Vec<String> {
    (0..shader.field_len())
        .filter(|&i| {
            shader.field_at(i).is_some_and(|field| {
                matches!(field.reflect_ref(), ReflectRef::Struct(s) if s.field(field_name).is_some())
            })
        })
        .filter_map(|i| shader.name_at(i).map(str::to_string))
        .collect()
}

pub struct CustomMaterialPlugin;

impl Plugin for CustomMaterialPlugin {
    fn build(&self, app: &mut App) {
        let packages =
            register_packages(&mut app.world_mut().resource_mut::<Assets<ShaderAsset>>());
        app.insert_resource(PackageShaders(packages));
        app.init_asset::<CustomMaterial>()
            .add_plugins(ErasedRenderAssetPlugin::<CustomMaterial>::default())
            .init_resource::<ShaderFiles>()
            .init_resource::<CustomVariants>()
            .add_systems(
                Update,
                reload_shaders.before(crate::render::material::add_custom_materials),
            )
            .add_systems(
                PostUpdate,
                check_entities_needing_specialization.after(AssetEventSystems),
            )
            .init_resource::<EntitiesNeedingSpecialization<CustomMaterial>>();

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app
            .add_systems(RenderStartup, init_custom_material_resources)
            .add_systems(
                ExtractSchedule,
                (
                    extract_custom_materials,
                    extract_custom_materials_needing_specialization
                        .in_set(DirtySpecializationSystems::CheckForChanges),
                    extract_custom_materials_that_need_specializations_removed
                        .in_set(DirtySpecializationSystems::CheckForRemovals),
                ),
            );
    }
}

fn init_custom_material_resources(
    mut bind_group_allocators: ResMut<MaterialBindGroupAllocators>,
    render_device: Res<RenderDevice>,
) {
    let bind_group_layout = BindGroupLayoutDescriptor::new("custom_material_layout", &[]);

    bind_group_allocators.insert(
        TypeId::of::<CustomMaterial>(),
        MaterialBindGroupAllocator::new(
            &render_device,
            "custom_material_allocator",
            None,
            bind_group_layout,
            None,
        ),
    );
}

impl ErasedRenderAsset for CustomMaterial {
    type SourceAsset = CustomMaterial;
    type ErasedAsset = PreparedMaterial;
    type Param = (
        SRes<DrawFunctions<Opaque3d>>,
        SRes<DrawFunctions<AlphaMask3d>>,
        SRes<DrawFunctions<Transparent3d>>,
        SRes<AssetServer>,
        SRes<RenderDevice>,
        SResMut<MaterialBindGroupAllocators>,
        SResMut<RenderMaterialBindings>,
        SRes<RenderAssets<GpuImage>>,
        SRes<RenderAssets<GpuShaderBuffer>>,
    );

    fn prepare_asset(
        source_asset: Self::SourceAsset,
        asset_id: AssetId<Self::SourceAsset>,
        (
            opaque_draw_functions,
            alpha_mask_draw_functions,
            transparent_draw_functions,
            _asset_server,
            render_device,
            bind_group_allocators,
            render_material_bindings,
            gpu_images,
            gpu_buffers,
        ): &mut SystemParamItem<Self::Param>,
    ) -> std::result::Result<Self::ErasedAsset, PrepareAssetError<Self::SourceAsset>> {
        let reflection = source_asset.shader.reflection();

        let layout_entries = reflection.bind_group_layout(MATERIAL_GROUP);
        let bind_group_layout =
            BindGroupLayoutDescriptor::new("custom_material_bind_group", &layout_entries);

        let bindings = reflection.create_bindings(
            MATERIAL_GROUP,
            &source_asset.shader,
            render_device,
            gpu_images,
            gpu_buffers,
        );

        let mut unprepared = BindGroupBuilder::default();
        for (index, resource) in bindings {
            let resource = match resource {
                OwnedBindingResource::Buffer(buffer) => UnpreparedBindingResource::Buffer(buffer),
                OwnedBindingResource::ShaderBuffer(handle) => {
                    UnpreparedBindingResource::ShaderBuffer(handle)
                }
                OwnedBindingResource::TextureView(dimension, view) => {
                    UnpreparedBindingResource::TextureView(dimension, view)
                }
                OwnedBindingResource::Sampler(kind, sampler) => {
                    UnpreparedBindingResource::Sampler(kind, sampler)
                }
                OwnedBindingResource::Data(data) => {
                    let start = unprepared.data_buffer.len() as u32;
                    unprepared.data_buffer.extend_from_slice(&data.0);
                    UnpreparedBindingResource::Data(start..unprepared.data_buffer.len() as u32)
                }
            };
            unprepared.binding_resources.push((index, resource));
        }

        let bind_group_allocator = bind_group_allocators
            .get_mut(&TypeId::of::<CustomMaterial>())
            .unwrap();

        let binding = match render_material_bindings.entry(asset_id.into()) {
            Entry::Occupied(mut occupied_entry) => {
                bind_group_allocator.free(*occupied_entry.get());
                let new_binding =
                    bind_group_allocator.allocate_unprepared(&mut unprepared, &bind_group_layout);
                *occupied_entry.get_mut() = new_binding;
                new_binding
            }
            Entry::Vacant(vacant_entry) => *vacant_entry.insert(
                bind_group_allocator.allocate_unprepared(&mut unprepared, &bind_group_layout),
            ),
        };

        // a draw function id only means something in its own phase
        let opaque_draw = opaque_draw_functions.read().id::<DrawMaterial>();
        let alpha_mask_draw = alpha_mask_draw_functions.read().id::<DrawMaterial>();
        let transparent_draw = transparent_draw_functions.read().id::<DrawMaterial>();

        let blend_state = source_asset.blend_state;
        let shader_handle = &source_asset.shader_handle;
        // A custom blend forces the sorted transparent phase (an arbitrary
        // blend equation can't be assumed commutative); otherwise honor the
        // explicitly-set alpha mode.
        let alpha_mode = if blend_state.is_some() {
            AlphaMode::Blend
        } else {
            source_asset.alpha_mode
        };
        let mut properties = MaterialProperties {
            mesh_pipeline_key_bits: ErasedMeshPipelineKey::new(MeshPipelineKey::empty()),
            base_specialize: Some(base_specialize),
            material_layout: Some(bind_group_layout),
            material_key: ErasedMaterialKey::new(CustomMaterialKey {
                shader: shader_handle.id(),
                blend_state,
                double_sided: source_asset.double_sided,
                depth_write: source_asset.depth_write,
                depth_test: source_asset.depth_test,
                instance_fill: source_asset.instance_fill,
                vertex_inputs: source_asset.vertex_inputs,
            }),
            user_specialize: Some(specialize),
            alpha_mode,
            alpha_cutoff: source_asset.mask,
            render_phase_type: bevy::pbr::alpha_mode_render_phase_type(
                alpha_mode,
                source_asset.mask,
            ),
            ..Default::default()
        };
        properties.add_draw_function(MainPassOpaqueDrawFunction, opaque_draw);
        properties.add_draw_function(MainPassAlphaMaskDrawFunction, alpha_mask_draw);
        properties.add_draw_function(MainPassTransparentDrawFunction, transparent_draw);
        if source_asset.has_vertex {
            properties.add_shader(MaterialVertexShader, shader_handle.clone());
        } else {
            properties.add_shader(
                MaterialVertexShader,
                crate::material::PROCESSING_VERTEX_SHADER,
            );
        }
        if source_asset.has_fragment {
            properties.add_shader(MaterialFragmentShader, shader_handle.clone());
        } else if source_asset.has_vertex {
            properties.add_shader(
                MaterialFragmentShader,
                crate::material::PROCESSING_FRAGMENT_SHADER,
            );
        }

        Ok(PreparedMaterial {
            binding,
            properties: Arc::new(properties),
        })
    }
}

fn extract_custom_materials(
    mut material_instances: ResMut<RenderMaterialInstances>,
    changed_query: Extract<
        Query<
            (Entity, &ViewVisibility, &CustomMaterial3d),
            Or<(Changed<ViewVisibility>, Changed<CustomMaterial3d>)>,
        >,
    >,
) {
    let last_change_tick = material_instances.current_change_tick;
    for (entity, view_visibility, material) in &changed_query {
        let vis = view_visibility.get();
        if vis {
            material_instances.instances.insert(
                entity.into(),
                RenderMaterialInstance {
                    asset_id: material.0.id().untyped(),
                    last_change_tick,
                },
            );
        } else {
            material_instances
                .instances
                .remove(&MainEntity::from(entity));
        }
    }
}

fn extract_custom_materials_needing_specialization(
    entities: Extract<Res<EntitiesNeedingSpecialization<CustomMaterial>>>,
    mut dirty: ResMut<DirtySpecializations>,
) {
    for entity in entities.changed.iter() {
        dirty.changed_renderables.insert(MainEntity::from(*entity));
    }
}

fn extract_custom_materials_that_need_specializations_removed(
    entities: Extract<Res<EntitiesNeedingSpecialization<CustomMaterial>>>,
    mut dirty: ResMut<DirtySpecializations>,
) {
    for entity in entities.removed.iter() {
        dirty.removed_renderables.insert(MainEntity::from(*entity));
    }
}

fn check_entities_needing_specialization(
    needs_specialization: Query<
        Entity,
        (
            Or<(
                Changed<Mesh3d>,
                AssetChanged<Mesh3d>,
                Changed<CustomMaterial3d>,
                AssetChanged<CustomMaterial3d>,
            )>,
            With<CustomMaterial3d>,
        ),
    >,
    mut entities: ResMut<EntitiesNeedingSpecialization<CustomMaterial>>,
    mut removed_mesh: RemovedComponents<Mesh3d>,
    mut removed_material: RemovedComponents<CustomMaterial3d>,
) {
    entities.changed.clear();
    entities.removed.clear();

    for entity in &needs_specialization {
        entities.changed.push(entity);
    }

    for entity in removed_mesh.read() {
        entities.removed.push(entity);
    }
    for entity in removed_material.read() {
        entities.removed.push(entity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "
        @group(3) @binding(0) var<uniform> tint: vec4<f32>;
        @fragment
        fn fragment() -> @location(0) vec4<f32> {
            return tint;
        }
    ";

    fn material() -> CustomMaterial {
        let (_, module) = compile_shader_with_features(SOURCE, &[], &ModuleSources::new()).unwrap();
        let mut shader = DynamicShader::new(module).unwrap();
        init_material_fields(&mut shader);
        CustomMaterial {
            shader,
            shader_handle: Handle::default(),
            compiled: AssetId::default(),
            has_vertex: false,
            has_fragment: true,
            vertex_inputs: 0,
            blend_state: None,
            inherit_blend: true,
            mask: None,
            alpha_mode: AlphaMode::Opaque,
            double_sided: None,
            depth_write: None,
            depth_test: None,
            instance_fill: true,
        }
    }

    const PARTICLES: VariantKey = VariantKey {
        blend_state: None,
        instance_fill: false,
        depth: Depth::DEFAULT,
    };

    /// Bevy's modules as shipped to editors, which is all an import can reach.
    fn exported_engine() -> ModuleSources {
        ENGINE
            .iter()
            .map(|module| (module.path.to_string(), Cow::Borrowed(module.source)))
            .collect()
    }

    #[test]
    fn a_shader_that_imports_the_mask_reads_the_materials_cutoff() {
        const MASKED: &str = "
            import { processing::material::mask };
            @fragment
            fn fragment() -> @location(0) vec4<f32> {
                mask(0.3);
                return vec4(1.0);
            }
        ";
        let (_, module) = compile_shader_with_features(MASKED, &[], &exported_engine()).unwrap();
        let mut masked = material();
        masked.shader = DynamicShader::new(module).unwrap();
        init_material_fields(&mut masked.shader);
        let cutoff = |material: &CustomMaterial| {
            let name = material
                .shader
                .reflection()
                .parameters()
                .find(|p| p.binding() == MASK_CUTOFF_BINDING)
                .and_then(|p| p.name().map(str::to_string))
                .expect("the cutoff is one of the shader's parameters");
            material
                .shader
                .field(&name)
                .and_then(|field| field.try_downcast_ref::<f32>().copied())
        };

        masked.mask = Some(0.5);
        apply_mask(&mut masked);
        assert_eq!(cutoff(&masked), Some(0.5));
        masked.mask = None;
        apply_mask(&mut masked);
        assert_eq!(cutoff(&masked), Some(0.0));

        let mut plain = material();
        plain.mask = Some(0.5);
        apply_mask(&mut plain);
    }

    #[test]
    fn a_shaders_own_bindings_stay_below_the_engines() {
        let compile = |source: &str| {
            let (_, module) =
                compile_shader_with_features(source, &[], &exported_engine()).unwrap();
            check_bindings(&module)
        };
        assert!(compile(SOURCE).is_ok());
        // the engine's own binding, reached through its module
        assert!(
            compile(
                "import { processing::material::mask_cutoff };
                @fragment
                fn fragment() -> @location(0) vec4<f32> {
                    return vec4(mask_cutoff);
                }"
            )
            .is_ok()
        );
        let error = compile(
            "@group(3) @binding(100) var<uniform> tint: vec4<f32>;
            @fragment
            fn fragment() -> @location(0) vec4<f32> {
                return tint;
            }",
        )
        .unwrap_err();
        assert!(error.to_string().contains("below 100"));
        // another group is not the material's
        assert!(
            compile(
                "@group(2) @binding(100) var<uniform> tint: vec4<f32>;
                @fragment
                fn fragment() -> @location(0) vec4<f32> {
                    return tint;
                }"
            )
            .is_ok()
        );
    }

    #[test]
    fn the_example_shaders_resolve_against_the_exported_packages() {
        let engine = exported_engine();
        for source in [
            include_str!("../../../../assets/shaders/custom_material.wesl"),
            include_str!("../../../../assets/shaders/custom_vertex.wesl"),
        ] {
            let (_, module) = compile_shader_with_features(source, &[], &engine).unwrap();
            assert!(has_stage(&module, naga::ShaderStage::Fragment));
        }
    }

    #[test]
    fn only_a_hand_declared_vertex_struct_needs_the_color_attribute() {
        let engine = exported_engine();
        let needs_color = |source: &str| {
            let (_, module) =
                compile_shader_with_features(source, &MISSING_FEATURES, &engine).unwrap();
            let inputs = stage_locations(&module, naga::ShaderStage::Vertex, false);
            inputs & (1 << COLOR_LOCATION) != 0
        };
        let ours = include_str!("../../../../assets/shaders/custom_vertex.wesl");
        assert!(!needs_color(ours), "`processing::mesh::Vertex` defaults it");

        let hand_declared = "
            import processing::mesh::VertexOutput;
            struct MyVertex {
                @location(0) position: vec3<f32>,
                @location(5) color: vec4<f32>,
            }
            @vertex
            fn vertex(vertex: MyVertex) -> VertexOutput {
                var out: VertexOutput;
                out.position = vec4(vertex.position, 1.0);
                out.color = vertex.color;
                return out;
            }
        ";
        assert!(needs_color(hand_declared));
    }

    #[test]
    fn an_exported_package_declares_what_it_imports() {
        let packages = shader_packages();
        let manifest = |name: &str| {
            let package = packages.iter().find(|p| p.name == name).unwrap();
            let (_, manifest) = package
                .files
                .iter()
                .find(|(f, _)| f == "wesl.toml")
                .unwrap();
            manifest.to_string()
        };
        assert!(manifest("processing").contains("bevy_pbr = { path = \"../bevy_pbr\" }"));
        assert!(manifest("bevy_pbr").contains("bevy_render"));
        assert!(!manifest("lygia").contains("[dependencies]"));
    }

    #[test]
    fn a_variant_is_reused_until_its_material_is_edited() {
        let mut materials = Assets::<CustomMaterial>::default();
        let original = materials.add(material());
        let mut variants = CustomVariants::default();
        let get = |variants: &mut CustomVariants, materials: &mut Assets<_>, edited| {
            variants
                .get(
                    materials,
                    &original,
                    PARTICLES,
                    Tick::new(edited),
                    CustomMaterial::apply_variant,
                )
                .unwrap()
        };

        variants.begin(&materials);
        let first = get(&mut variants, &mut materials, 1);
        assert!(!materials.get(&first).unwrap().instance_fill);

        materials.get_mut(&first).unwrap().mask = Some(0.5);
        variants.begin(&materials);
        let second = get(&mut variants, &mut materials, 1);
        assert_eq!(first.id(), second.id());
        assert_eq!(materials.len(), 2);
        assert_eq!(
            materials.get(&second).unwrap().mask,
            Some(0.5),
            "an unedited material's variant is left alone"
        );
    }

    #[test]
    fn a_variant_follows_its_original() {
        let mut materials = Assets::<CustomMaterial>::default();
        let original = materials.add(material());
        let mut variants = CustomVariants::default();
        variants.begin(&materials);
        let variant = variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
                Tick::new(1),
                CustomMaterial::apply_variant,
            )
            .unwrap();

        materials.get_mut(&original).unwrap().double_sided = Some(false);
        variants.begin(&materials);
        let synced = variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
                Tick::new(2),
                CustomMaterial::apply_variant,
            )
            .unwrap();

        assert_eq!(variant.id(), synced.id());
        let synced = materials.get(&synced).unwrap();
        assert_eq!(synced.double_sided, Some(false));
        assert!(!synced.instance_fill, "the override survives the sync");
    }

    #[test]
    fn variants_go_with_their_original() {
        let mut materials = Assets::<CustomMaterial>::default();
        let original = materials.add(material());
        let mut variants = CustomVariants::default();
        variants.begin(&materials);
        variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
                Tick::new(1),
                CustomMaterial::apply_variant,
            )
            .unwrap();

        materials.remove(&original);
        variants.begin(&materials);
        assert!(variants.variants.is_empty());
    }
}
