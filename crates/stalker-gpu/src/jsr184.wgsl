
const MAX_SCENE_LIGHTS: u32 = 40u;
const ALPHA_UNORM_TOLERANCE: f32 = 0.0019607843;

struct Light {
    position_mode: vec4<f32>,
    direction_intensity: vec4<f32>,
    color_spot_cos: vec4<f32>,
    attenuation_spot_exponent: vec4<f32>,
};

struct Camera {
    view_projection: mat4x4<f32>,
    inspection: vec4<f32>,
    light_meta: vec4<f32>,
    eye_position: vec4<f32>,
    lights: array<Light, 40>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) texcoord: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) model_0: vec4<f32>,
    @location(5) model_1: vec4<f32>,
    @location(6) model_2: vec4<f32>,
    @location(7) model_3: vec4<f32>,
    @location(8) normal_0: vec4<f32>,
    @location(9) normal_1: vec4<f32>,
    @location(10) normal_2: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) texcoord: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) world_position: vec3<f32>,
};

struct Material {
    color: vec4<f32>,
    parameters: vec4<f32>,
    emissive: vec4<f32>,
    ambient: vec4<f32>,
};

@group(1) @binding(0)
var material_texture: texture_2d<f32>;

@group(1) @binding(1)
var material_sampler: sampler;

@group(1) @binding(2)
var<uniform> material: Material;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let model = mat4x4<f32>(input.model_0, input.model_1, input.model_2, input.model_3);
    let normal_matrix = mat3x3<f32>(input.normal_0.xyz, input.normal_1.xyz, input.normal_2.xyz);
    let world_position = model * vec4<f32>(input.position, 1.0);
    output.clip_position = camera.view_projection * world_position;
    output.normal = normalize(normal_matrix * input.normal);
    output.texcoord = input.texcoord;
    output.color = input.color;
    output.world_position = world_position.xyz;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    var normal = input.normal;
    if (material.parameters.z > 0.5
        || (camera.inspection.x > 0.5 && camera.inspection.y < 0.5)) && !front_facing {
        normal = -normal;
    }
    let sampled = textureSample(material_texture, material_sampler, input.texcoord);
    let surface = mix(vec4<f32>(1.0), sampled, material.parameters.y);
    let texture_alpha = mix(1.0, surface.a, material.emissive.w);
    let alpha = texture_alpha * input.color.a * material.color.a;
    // Texture alpha originates in 8-bit UNORM data. WebGL shader lowering can
    // evaluate a sampled 255 value infinitesimally below 1.0, so an exact 100%
    // alpha threshold produced stippled holes across otherwise opaque Z1
    // textures. Half of one UNORM step preserves the integer cutoff: 254 still
    // fails a 255 threshold while decoded 255 remains solid.
    if alpha + ALPHA_UNORM_TOLERANCE < material.parameters.x {
        discard;
    }

    var lit = material.emissive.rgb;
    if material.parameters.w > 0.5 {
        lit += material.color.rgb;
    } else if camera.light_meta.x < 0.5 {
        // Standalone assets without recovered lights retain a neutral museum
        // inspection rig so they remain legible.
        let fallback_light = normalize(select(
            vec3<f32>(0.35, 0.8, 0.5),
            vec3<f32>(0.35, 0.5, 0.8),
            camera.light_meta.y > 0.5,
        ));
        let diffuse = max(dot(normal, fallback_light), 0.0);
        let rim = pow(1.0 - abs(normal.z), 2.0) * 0.16;
        lit += material.color.rgb * (0.2 + diffuse * 0.72 + rim);
    } else {
        for (var i = 0u; i < MAX_SCENE_LIGHTS; i += 1u) {
            if f32(i) >= camera.light_meta.x {
                break;
            }
            let scene_light = camera.lights[i];
            let mode = u32(scene_light.position_mode.w + 0.5);
            if mode == 128u {
                lit += material.ambient.rgb * scene_light.color_spot_cos.rgb
                    * scene_light.direction_intensity.w;
                continue;
            }

            var to_light = -scene_light.direction_intensity.xyz;
            var attenuation = 1.0;
            var inside_spot = true;
            if mode == 130u || mode == 131u {
                let light_delta = scene_light.position_mode.xyz - input.world_position;
                let distance_to_light = length(light_delta);
                if distance_to_light > 0.000001 {
                    to_light = light_delta / distance_to_light;
                }
                let attenuation_terms = scene_light.attenuation_spot_exponent.xyz;
                attenuation = 1.0 / max(
                    attenuation_terms.x
                        + attenuation_terms.y * distance_to_light
                        + attenuation_terms.z * distance_to_light * distance_to_light,
                    0.000001,
                );
                if mode == 131u {
                    let from_light = -to_light;
                    let spot_alignment = dot(
                        from_light,
                        normalize(scene_light.direction_intensity.xyz),
                    );
                    inside_spot = spot_alignment >= scene_light.color_spot_cos.w;
                    if inside_spot {
                        attenuation *= pow(
                            max(spot_alignment, 0.0),
                            scene_light.attenuation_spot_exponent.w,
                        );
                    }
                }
            }
            if inside_spot {
                let diffuse = max(dot(normal, normalize(to_light)), 0.0);
                lit += material.color.rgb * scene_light.color_spot_cos.rgb
                    * scene_light.direction_intensity.w * attenuation * diffuse;
            }
        }
    }
    // JSR-184 lighting is fixed-function OpenGL 1.3: the accumulated lit
    // color is clamped to [0, 1] *before* texture modulation, and the
    // recovered device path does the same (world_render's pack_argb packs the
    // vertex color to bytes ahead of the rasterizer's texture modulate).
    // Without this clamp a room whose recovered lights sum past one -- l0
    // runs ambient 0x959595 at intensity 3 plus two omnis -- multiplies every
    // texel ABOVE its own value and the level washes out. The museum fallback
    // rig and all checked goldens stay below 1, so this is exact for them.
    let lit_clamped = clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(surface.rgb * input.color.rgb * lit_clamped, alpha);
}
