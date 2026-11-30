use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use bevy::platform::collections::hash_map::Entry;
use wesl::PkgResolver;
use wesl::syntax::{ModulePath, PathOrigin};

wesl::wesl_pkg!(processing);
wesl::wesl_pkg!(lygia);

use bevy::{
    asset::{AsAssetId, AssetEventSystems},
    core_pipeline::core_3d::{AlphaMask3d, Opaque3d, Transparent3d},
    ecs::system::{
        SystemParamItem,
        lifetimeless::{SRes, SResMut},
    },
    material::{
        MaterialProperties, RenderPhaseType,
        descriptor::RenderPipelineDescriptor,
        key::{ErasedMaterialKey, ErasedMaterialPipelineKey, ErasedMeshPipelineKey},
        specialize::SpecializedMeshPipelineError,
    },
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef},
    pbr::{
        DrawMaterial, EntitiesNeedingSpecialization, MainPassAlphaMaskDrawFunction,
        MainPassOpaqueDrawFunction, MainPassTransparentDrawFunction, MaterialBindGroupAllocator,
        MaterialBindGroupAllocators, MaterialFragmentShader, MaterialVertexShader, MeshPipelineKey,
        PreparedMaterial, RenderMaterialBindings, RenderMaterialInstance, RenderMaterialInstances,
        base_specialize,
    },
    prelude::*,
    reflect::{PartialReflect, ReflectMut, ReflectRef, structs::Struct},
    render::{
        Extract, RenderApp, RenderStartup,
        camera::{DirtySpecializationSystems, DirtySpecializations},
        erased_render_asset::{ErasedRenderAsset, ErasedRenderAssetPlugin, PrepareAssetError},
        render_asset::RenderAssets,
        render_phase::DrawFunctions,
        render_resource::{
            BindGroupLayoutDescriptor, BindingResources, BlendState, Face, UnpreparedBindGroup,
        },
        renderer::RenderDevice,
        storage::GpuShaderBuffer,
        sync_world::MainEntity,
        texture::GpuImage,
    },
};

use bevy_naga_reflect::dynamic_shader::DynamicShader;

use bevy::shader::Shader as ShaderAsset;

use crate::render::material::UntypedMaterial;
use crate::shader_value::ShaderValue;
use processing_core::config::{Config, ConfigKey};
use processing_core::error::{ProcessingError, Result};

#[derive(Clone, Hash, PartialEq)]
struct CustomMaterialKey {
    shader: AssetId<ShaderAsset>,
    blend_state: Option<BlendState>,
    double_sided: Option<bool>,
    depth_write: Option<bool>,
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
    crate::material::apply_pipeline_state(descriptor, key.blend_state, key.depth_write);
    // two-sided unless asked otherwise, like every other material
    descriptor.primitive.cull_mode = match key.double_sided {
        Some(false) => Some(Face::Back),
        _ => None,
    };
    if crate::material::uses_processing_vertex(descriptor) {
        if key.instance_fill {
            descriptor.vertex.shader_defs.push("INSTANCE_FILL".into());
        }
        // a fragment stage reads a uv and a color whether or not the mesh has them
        if !layout.0.contains(Mesh::ATTRIBUTE_COLOR) {
            crate::material::output_missing_colors(descriptor);
        }
        if !layout.0.contains(Mesh::ATTRIBUTE_UV_0) {
            crate::material::output_missing_uvs(descriptor);
        }
    } else {
        // the mesh must have every attribute the vertex stage reads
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
    pub shader_handle: Handle<ShaderAsset>,
    /// the shader that reads the mesh tag as a particle index
    pub particles_shader_handle: Handle<ShaderAsset>,
    pub has_vertex: bool,
    pub has_fragment: bool,
    /// the vertex input locations the vertex stage reads, as bits
    pub vertex_inputs: u32,
    pub blend_state: Option<BlendState>,
    pub alpha_mode: AlphaMode,
    pub double_sided: Option<bool>,
    pub depth_write: Option<bool>,
    /// the fill is the sRGB8 RGBA color packed in each instance's `MeshTag`
    pub instance_fill: bool,
}

/// How a draw needs a material to differ from the one the sketch made.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct VariantKey {
    pub blend_state: Option<BlendState>,
    pub instance_fill: bool,
}

/// Copies of materials for the draws that need them changed, kept in step with the originals.
#[derive(Resource)]
pub(crate) struct Variants<A: Asset> {
    /// bumped whenever a material may have been written
    generation: u64,
    variants: HashMap<(AssetId<A>, VariantKey), (Handle<A>, u64)>,
}

pub(crate) type CustomVariants = Variants<CustomMaterial>;

impl<A: Asset> Default for Variants<A> {
    fn default() -> Self {
        Self {
            generation: 0,
            variants: HashMap::new(),
        }
    }
}

impl<A: Asset + Clone> Variants<A> {
    /// Starts a flush; `changed` is whether any material was written since the last one.
    pub(crate) fn begin(&mut self, changed: bool, materials: &Assets<A>) {
        if changed {
            self.generation += 1;
            self.variants
                .retain(|(original, _), _| materials.contains(*original));
        }
    }

    /// The variant of `original` for `key`, made or brought up to date as needed.
    pub(crate) fn get(
        &mut self,
        materials: &mut Assets<A>,
        original: &Handle<A>,
        key: VariantKey,
        apply: impl Fn(&mut A, VariantKey),
    ) -> Option<Handle<A>> {
        let current = self.generation;
        let make = |source: &A| {
            let mut variant = source.clone();
            apply(&mut variant, key);
            variant
        };
        let source = materials.get(original)?;
        match self.variants.get_mut(&(original.id(), key)) {
            Some((handle, generation)) => {
                if *generation != current {
                    let variant = make(source);
                    if let Some(mut stale) = materials.get_mut(handle.id()) {
                        *stale = variant;
                    }
                    *generation = current;
                }
                Some(handle.clone())
            }
            None => {
                let handle = materials.add(make(source));
                self.variants
                    .insert((original.id(), key), (handle.clone(), current));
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
    }
}

#[derive(Component)]
pub struct Shader {
    pub module: naga::Module,
    pub shader_handle: Handle<ShaderAsset>,
    /// the shader that reads the mesh tag as a particle index
    pub particles_handle: Handle<ShaderAsset>,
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

struct ProcessingResolver<'a> {
    entry_source: &'a str,
    pkg_resolver: PkgResolver,
}

impl wesl::Resolver for ProcessingResolver<'_> {
    fn resolve_source<'a>(
        &'a self,
        path: &ModulePath,
    ) -> std::result::Result<Cow<'a, str>, wesl::ResolveError> {
        // check for the entry module first (its parsed path has Package origin)
        if path.to_string() == "entry" {
            return Ok(Cow::Borrowed(self.entry_source));
        }

        match &path.origin {
            PathOrigin::Package(pkg) => {
                // wesl encodes a cross-package import as a synthetic "parent/child"
                // origin (e.g. importing processing from the entry module yields
                // "entry/processing"). The real package is the leaf.
                let leaf = pkg.rsplit('/').next().unwrap();
                let mut fixed = path.clone();
                fixed.origin = PathOrigin::Package(leaf.to_string());
                self.pkg_resolver.resolve_source(&fixed)
            }
            _ => Err(wesl::ResolveError::ModuleNotFound(
                path.clone(),
                format!("unknown module: {}", path),
            )),
        }
    }
}

// wgsl-analyzer rejects lygia's own `unstable_2025` edition.
const PACKAGE_MANIFEST: &str = "edition = \"2026_pre\"\nroot = \".\"\n";

/// A built-in WESL package as source files, for editor tooling to resolve imports against.
pub struct ShaderPackage {
    pub name: &'static str,
    /// `(path relative to the package root, contents)`
    pub files: Vec<(String, &'static str)>,
}

fn package_files(pkg: &'static wesl::CodegenPkg, extra: &[(&str, &'static str)]) -> ShaderPackage {
    fn walk(
        module: &'static wesl::CodegenModule,
        dir: &str,
        files: &mut Vec<(String, &'static str)>,
    ) {
        for sub in module.submodules {
            // a directory module has no source of its own
            if !sub.source.is_empty() || sub.submodules.is_empty() {
                files.push((format!("{dir}{}.wesl", sub.name), sub.source));
            }
            walk(sub, &format!("{dir}{}/", sub.name), files);
        }
    }
    let mut files = vec![
        ("wesl.toml".to_string(), PACKAGE_MANIFEST),
        ("package.wesl".to_string(), pkg.root.source),
    ];
    files.extend(
        extra
            .iter()
            .map(|(path, contents)| (path.to_string(), *contents)),
    );
    walk(pkg.root, "", &mut files);
    ShaderPackage {
        name: pkg.root.name,
        files,
    }
}

/// The WESL packages every shader can import, exactly as the runtime resolves them.
pub fn shader_packages() -> Vec<ShaderPackage> {
    vec![
        package_files(&processing::PACKAGE, &[]),
        package_files(
            &lygia::PACKAGE,
            &[("LICENSE.md", include_str!("../../../../lygia/LICENSE.md"))],
        ),
    ]
}

pub(crate) fn compile_shader_with_features(
    source: &str,
    features: &[(&str, bool)],
) -> Result<(String, naga::Module)> {
    let mut pkg_resolver = PkgResolver::new();
    pkg_resolver.add_package(&processing::PACKAGE);
    pkg_resolver.add_package(&lygia::PACKAGE);

    let resolver = ProcessingResolver {
        entry_source: source,
        pkg_resolver,
    };
    let module_path: ModulePath = "entry".parse().unwrap();
    let mut options = wesl::CompileOptions {
        imports: true,
        strip: false,
        ..Default::default()
    };
    for (name, enabled) in [(TAG_IS_FILL, true)].iter().chain(features) {
        options
            .features
            .flags
            .insert((*name).to_string(), (*enabled).into());
    }
    let compiled = wesl::compile(&module_path, &resolver, &wesl::EscapeMangler, &options)
        .map_err(|e| ProcessingError::ShaderCompilationError(e.to_string()))?;
    let wgsl = compiled.to_string();
    let module = naga::front::wgsl::parse_str(&wgsl)
        .map_err(|e| ProcessingError::ShaderCompilationError(e.to_string()))?;
    Ok((wgsl, module))
}

/// The feature `processing::mesh` reads the mesh tag as a fill under.
const TAG_IS_FILL: &str = "tag_is_fill";

/// A compiled shader, and the variant for particles when it differs.
struct Compiled {
    wgsl: String,
    module: naga::Module,
    particles_wgsl: Option<String>,
}

impl Compiled {
    fn new(source: &str, features: &[(&str, bool)]) -> Result<Self> {
        let (wgsl, module) = compile_shader_with_features(source, features)?;
        check_stages(&module)?;
        // only a vertex stage can read the tag
        let particles_wgsl = if has_stage(&module, naga::ShaderStage::Vertex) {
            let mut features = features.to_vec();
            features.push((TAG_IS_FILL, false));
            let (particles_wgsl, _) = compile_shader_with_features(source, &features)?;
            (particles_wgsl != wgsl).then_some(particles_wgsl)
        } else {
            None
        };
        Ok(Self {
            wgsl,
            module,
            particles_wgsl,
        })
    }

    fn add(self, shaders: &mut Assets<ShaderAsset>) -> Shader {
        let shader_handle = shaders.add(ShaderAsset::from_wgsl(self.wgsl, "custom_material"));
        let particles_handle = match self.particles_wgsl {
            Some(wgsl) => shaders.add(ShaderAsset::from_wgsl(wgsl, "custom_material")),
            None => shader_handle.clone(),
        };
        Shader {
            module: self.module,
            shader_handle,
            particles_handle,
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
    let shader = Compiled::new(&source, &[])?.add(&mut shaders);
    Ok(commands.spawn(shader).id())
}

pub fn create_shader_with_features(
    In((source, features)): In<(String, Vec<(String, bool)>)>,
    mut commands: Commands,
    mut shaders: ResMut<Assets<ShaderAsset>>,
) -> Result<Entity> {
    let feats: Vec<(&str, bool)> = features.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let shader = Compiled::new(&source, &feats)?.add(&mut shaders);
    Ok(commands.spawn(shader).id())
}

pub fn load_shader(In(path): In<String>, world: &mut World) -> Result<Entity> {
    use bevy::asset::{
        AssetPath, LoadState, handle_internal_asset_events,
        io::{AssetSourceId, embedded::GetAssetServer},
    };
    use bevy::ecs::system::RunSystemOnce;

    // url-scheme paths (e.g. `embedded://crate/foo.wgsl`) carry their own
    // source; relative paths route through the configured asset directory
    let asset_path: AssetPath = if path.contains("://") {
        AssetPath::parse(&path).into_owned()
    } else {
        let config = world.resource::<Config>();
        let path = std::path::PathBuf::from(path);
        match config.get(ConfigKey::AssetRootPath) {
            Some(_) => {
                AssetPath::from_path_buf(path).with_source(AssetSourceId::from("assets_directory"))
            }
            None => AssetPath::from_path_buf(path),
        }
    };

    let handle: Handle<ShaderAsset> = world.get_asset_server().load(asset_path);

    while let LoadState::Loading = world.get_asset_server().load_state(&handle) {
        world.run_system_once(handle_internal_asset_events).unwrap();
    }

    let source = shader_file_source(world.resource::<Assets<ShaderAsset>>(), handle.id())?;
    let shader = Compiled::new(&source, &[])?.add(&mut world.resource_mut::<Assets<ShaderAsset>>());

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
    mut programs: Query<&mut Shader>,
    mut shaders: ResMut<Assets<ShaderAsset>>,
    mut materials: ResMut<Assets<CustomMaterial>>,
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
            let compiled = Compiled::new(&source, &[]);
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
            let old = std::mem::replace(&mut entry.compiled, new.shader_handle.id());

            for mut program in &mut programs {
                if program.shader_handle.id() == old {
                    program.module = module.clone();
                    program.shader_handle = new.shader_handle.clone();
                    program.particles_handle = new.particles_handle.clone();
                }
            }

            let using: Vec<_> = materials
                .iter()
                .filter(|(_, m)| m.shader_handle.id() == old)
                .map(|(id, _)| id)
                .collect();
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
                material.shader_handle = new.shader_handle.clone();
                material.particles_shader_handle = new.particles_handle.clone();
                material.has_vertex = has_stage(&module, naga::ShaderStage::Vertex);
                material.has_fragment = has_stage(&module, naga::ShaderStage::Fragment);
                material.vertex_inputs = stage_locations(&module, naga::ShaderStage::Vertex, false);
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
        .map_err(|e| ProcessingError::ShaderCompilationError(e.to_string()))?;
    init_material_fields(&mut shader);

    let material = CustomMaterial {
        shader,
        shader_handle: program.shader_handle.clone(),
        particles_shader_handle: program.particles_handle.clone(),
        has_vertex,
        has_fragment,
        vertex_inputs: stage_locations(&program.module, naga::ShaderStage::Vertex, false),
        blend_state: None,
        alpha_mode: AlphaMode::Opaque,
        double_sided: None,
        depth_write: None,
        instance_fill: true,
    };
    let handle = custom_materials.add(material);
    Ok(commands.spawn(UntypedMaterial(handle.untyped())).id())
}

pub fn set_property(material: &mut CustomMaterial, name: &str, value: &ShaderValue) -> Result<()> {
    let reflect_value: Box<dyn PartialReflect> = shader_value_to_reflect(value)?;
    apply_reflect_field(&mut material.shader, name, &*reflect_value)
}

pub(crate) fn apply_reflect_field(
    shader: &mut DynamicShader,
    name: &str,
    value: &dyn PartialReflect,
) -> Result<()> {
    if let Some(field) = shader.field_mut(name) {
        apply_field_coerced(field, value);
        return Ok(());
    }

    // `struct.field` picks a struct explicitly
    let (param_name, field_name) = match name.split_once('.') {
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
    if let Some(param) = shader.field_mut(&param_name)
        && let ReflectMut::Struct(s) = param.reflect_mut()
        && let Some(field) = s.field_mut(field_name)
    {
        apply_field_coerced(field, value);
        return Ok(());
    }

    Err(ProcessingError::UnknownShaderProperty(name.to_string()))
}

pub(crate) fn apply_field_coerced(field: &mut dyn PartialReflect, value: &dyn PartialReflect) {
    if let Some(coerced) = coerce_numeric(field, value) {
        field.apply(coerced.as_ref());
    } else {
        field.apply(value);
    }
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
        app.init_asset::<CustomMaterial>()
            .add_plugins(ErasedRenderAssetPlugin::<CustomMaterial>::default())
            .init_resource::<ShaderFiles>()
            .init_resource::<CustomVariants>()
            .add_systems(
                Update,
                reload_shaders.before(crate::render::flush_draw_commands),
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

        let unprepared = UnpreparedBindGroup {
            bindings: BindingResources(bindings),
        };

        let bind_group_allocator = bind_group_allocators
            .get_mut(&TypeId::of::<CustomMaterial>())
            .unwrap();

        let binding = match render_material_bindings.entry(asset_id.into()) {
            Entry::Occupied(mut occupied_entry) => {
                bind_group_allocator.free(*occupied_entry.get());
                let new_binding =
                    bind_group_allocator.allocate_unprepared(unprepared, &bind_group_layout);
                *occupied_entry.get_mut() = new_binding;
                new_binding
            }
            Entry::Vacant(vacant_entry) => *vacant_entry
                .insert(bind_group_allocator.allocate_unprepared(unprepared, &bind_group_layout)),
        };

        // a draw function id only means something in its own phase
        let opaque_draw = opaque_draw_functions.read().id::<DrawMaterial>();
        let alpha_mask_draw = alpha_mask_draw_functions.read().id::<DrawMaterial>();
        let transparent_draw = transparent_draw_functions.read().id::<DrawMaterial>();

        let blend_state = source_asset.blend_state;
        let shader_handle = if source_asset.instance_fill {
            &source_asset.shader_handle
        } else {
            &source_asset.particles_shader_handle
        };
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
                instance_fill: source_asset.instance_fill,
                vertex_inputs: source_asset.vertex_inputs,
            }),
            user_specialize: Some(specialize),
            alpha_mode,
            render_phase_type: match alpha_mode {
                AlphaMode::Blend
                | AlphaMode::Premultiplied
                | AlphaMode::Add
                | AlphaMode::Multiply => RenderPhaseType::Transparent,
                AlphaMode::Mask(_) => RenderPhaseType::AlphaMask,
                AlphaMode::Opaque | AlphaMode::AlphaToCoverage => RenderPhaseType::Opaque,
            },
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
        let (_, module) = compile_shader_with_features(SOURCE, &[]).unwrap();
        let mut shader = DynamicShader::new(module).unwrap();
        init_material_fields(&mut shader);
        CustomMaterial {
            shader,
            shader_handle: Handle::default(),
            particles_shader_handle: Handle::default(),
            has_vertex: false,
            has_fragment: true,
            vertex_inputs: 0,
            blend_state: None,
            alpha_mode: AlphaMode::Opaque,
            double_sided: None,
            depth_write: None,
            instance_fill: true,
        }
    }

    const PARTICLES: VariantKey = VariantKey {
        blend_state: None,
        instance_fill: false,
    };

    #[test]
    fn a_variant_is_reused_until_a_material_changes() {
        let mut materials = Assets::<CustomMaterial>::default();
        let original = materials.add(material());
        let mut variants = CustomVariants::default();

        variants.begin(true, &materials);
        let first = variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
                CustomMaterial::apply_variant,
            )
            .unwrap();
        assert!(!materials.get(&first).unwrap().instance_fill);

        variants.begin(false, &materials);
        let second = variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
                CustomMaterial::apply_variant,
            )
            .unwrap();
        assert_eq!(first.id(), second.id());
        assert_eq!(materials.len(), 2);
    }

    #[test]
    fn a_variant_follows_its_original() {
        let mut materials = Assets::<CustomMaterial>::default();
        let original = materials.add(material());
        let mut variants = CustomVariants::default();
        variants.begin(true, &materials);
        let variant = variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
                CustomMaterial::apply_variant,
            )
            .unwrap();

        materials.get_mut(&original).unwrap().double_sided = Some(false);
        variants.begin(true, &materials);
        let synced = variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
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
        variants.begin(true, &materials);
        variants
            .get(
                &mut materials,
                &original,
                PARTICLES,
                CustomMaterial::apply_variant,
            )
            .unwrap();

        materials.remove(&original);
        variants.begin(true, &materials);
        assert!(variants.variants.is_empty());
    }
}
