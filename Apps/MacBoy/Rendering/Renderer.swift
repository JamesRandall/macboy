import MetalKit
import BoyKit

/// Draws the console's picture with Metal, letterboxed at its screen's shape.
@MainActor
final class Renderer: NSObject, MTKViewDelegate {
    let device: MTLDevice
    private let queue: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState
    private var texture: MTLTexture?
    private var shown: UInt64 = .max
    private var shownAt: UInt64 = .max
    private weak var showing: EmulatorHost?
    /// Whose picture the window last had.
    private(set) weak var drawn: EmulatorHost?

    static func place(shown a: Double, in s: CGSize) -> CGRect {
        var w = s.width, h = s.width / a
        if h > s.height { h = s.height; w = h * a }
        return CGRect(x: (s.width - w) / 2, y: (s.height - h) / 2, width: w, height: h)
    }

    struct Uniforms { var style: UInt32, dulled: UInt32, perDot: Float, grey: Float, paper: SIMD4<Float> }

    init?(device: MTLDevice, format: MTLPixelFormat) {
        guard let q = device.makeCommandQueue() else { return nil }
        self.device = device
        queue = q
        do {
            let library = try device.makeLibrary(source: Self.shaders, options: nil)
            let d = MTLRenderPipelineDescriptor()
            d.vertexFunction = library.makeFunction(name: "vertexMain")
            d.fragmentFunction = library.makeFunction(name: "fragmentMain")
            d.colorAttachments[0].pixelFormat = format
            pipeline = try device.makeRenderPipelineState(descriptor: d)
        } catch {
            NSLog("MacBoy: Metal: \(error)")
            return nil
        }
        super.init()
    }

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

    func draw(in view: MTKView) {
        guard let pass = view.currentRenderPassDescriptor, let drawable = view.currentDrawable, let c = queue.makeCommandBuffer() else { return }
        encode(c, pass, view.drawableSize)
        drawn = showing
        c.present(drawable)
        c.commit()
    }

    private func encode(_ c: MTLCommandBuffer, _ pass: MTLRenderPassDescriptor, _ size: CGSize) {
        let host = Machine.shared.host
        if host !== showing { showing = host; texture = nil }
        if let p = host?.published, p.picture.number != shown || p.now != shownAt || texture == nil {
            let f = p.picture
            (shown, shownAt) = (f.number, p.now)
            if texture == nil || texture?.width != f.width || texture?.height != f.height {
                let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: f.width, height: f.height, mipmapped: false)
                d.usage = .shaderRead
                texture = device.makeTexture(descriptor: d)
            }
            f.pixels.withUnsafeBytes { texture?.replace(region: MTLRegionMake2D(0, 0, f.width, f.height), mipmapLevel: 0, withBytes: $0.baseAddress!, bytesPerRow: f.width * 4) }
        }
        guard let texture, let e = c.makeRenderCommandEncoder(descriptor: pass) else { return }
        let settings = AppSettings.shared
        let r = Self.place(shown: Double(texture.width) / Double(texture.height), in: size)
        let (w, h) = (r.width, r.height)
        e.setViewport(MTLViewport(originX: (size.width - w) / 2, originY: (size.height - h) / 2, width: w, height: h, znear: 0, zfar: 1))
        e.setRenderPipelineState(pipeline)
        e.setFragmentTexture(texture, index: 0)
        let paper = settings.greys.shades[0]
        let style: UInt32 = switch settings.displayStyle { case .sharp: 0; case .smooth: 1; case .lcd: 2 }
        var u = Uniforms(style: style, dulled: settings.screenColours && Machine.shared.model == "color" ? 1 : 0, perDot: Float(h) / Float(texture.height),
                         grey: ["dmg", "pocket"].contains(Machine.shared.model) ? 1 : 0, paper: SIMD4(Float(paper >> 16 & 255), Float(paper >> 8 & 255), Float(paper & 255), 255) / 255)
        e.setFragmentBytes(&u, length: MemoryLayout<Uniforms>.stride, index: 0)
        e.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        e.endEncoding()
    }

    /// The picture as the window would show it.
    func image(width: Int, height: Int) -> CGImage? {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width, height: height, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .shared
        guard let t = device.makeTexture(descriptor: d), let c = queue.makeCommandBuffer() else { return nil }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = t
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].storeAction = .store
        encode(c, pass, CGSize(width: width, height: height))
        c.commit()
        c.waitUntilCompleted()
        var px = [UInt32](repeating: 0, count: width * height)
        t.getBytes(&px, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        return CGImage.pixels(px.map { $0 & 0xFF00_FF00 | $0 >> 16 & 0xFF | ($0 & 0xFF) << 16 }, width: width, height: height)
    }

    static let shaders = """
    #include <metal_stdlib>
    using namespace metal;
    struct VOut { float4 position [[position]]; float2 uv; };
    struct Uniforms { uint style; uint dulled; float perDot; float grey; float4 paper; };

    vertex VOut vertexMain(uint id [[vertex_id]]) {
        float2 c[4] = { float2(-1, -1), float2(1, -1), float2(-1, 1), float2(1, 1) };
        VOut o;
        o.position = float4(c[id], 0, 1);
        o.uv = float2((c[id].x + 1) * 0.5, (1 - c[id].y) * 0.5);
        return o;
    }

    // Whole pixels, with only their edges blended: no shimmer at odd sizes.
    float2 crisp(float2 uv, float2 size) {
        float2 p = uv * size, seam = floor(p + 0.5), w = fwidth(p);
        return (seam + clamp((p - seam) / w, -0.5, 0.5)) / size;
    }
    // What a Color's own screen made of a colour: each with a good deal of the others', and nothing quite white or black.
    float3 onItsScreen(float3 c) {
        c = pow(c, 2.2);
        c = float3(c.r * 0.80 + c.g * 0.17 + c.b * 0.03, c.r * 0.10 + c.g * 0.72 + c.b * 0.18, c.r * 0.11 + c.g * 0.19 + c.b * 0.70);
        return pow(saturate(c * 0.90 + 0.008), 1 / 2.2);
    }

    fragment float4 fragmentMain(VOut in [[stage_in]], texture2d<float> t [[texture(0)]], constant Uniforms &u [[buffer(0)]]) {
        constexpr sampler linear(filter::linear, address::clamp_to_edge);
        float2 size = float2(t.get_width(), t.get_height());
        float3 c = t.sample(linear, u.style == 1 ? in.uv : crisp(in.uv, size)).rgb;
        if (u.dulled) { c = onItsScreen(c); }
        // Each dot's three stripes, side by side, with a dark line round the lot. They need room to be seen.
        float strength = u.style == 2 ? saturate((u.perDot - 2) / 2) : 0;
        if (strength > 0 && u.grey > 0) {
            // The first ones had no stripes, or light of their own: dark dots over a pale back, on which they cast a shadow.
            float2 p = fract(in.uv * size), w = 1 / float2(u.perDot), edge = 0.07 + w * 0.5;
            float2 in2 = smoothstep(0, edge, p) * smoothstep(0, edge, 1 - p);
            float3 cast = t.sample(linear, crisp(in.uv - 0.42 / size, size)).rgb;
            float dark = 1 - saturate(dot(cast, float3(0.3, 0.6, 0.1)) / dot(u.paper.rgb, float3(0.3, 0.6, 0.1)));
            float3 back = u.paper.rgb * (1 - 0.22 * dark);
            return float4(mix(c, mix(back, min(c, back), 0.25 + 0.75 * in2.x * in2.y), strength), 1);
        }
        if (strength > 0) {
            float2 p = fract(in.uv * size), w = 1 / float2(u.perDot);
            float across = smoothstep(0, 0.10 + w.x * 0.5, p.x) * smoothstep(0, 0.10 + w.x * 0.5, 1 - p.x);
            float down = smoothstep(0, 0.12 + w.y * 0.5, p.y) * smoothstep(0, 0.12 + w.y * 0.5, 1 - p.y);
            float3 stripe = 0.80 + 0.34 * saturate(1 - 2.2 * abs(p.x - float3(1, 3, 5) / 6));
            float3 lit = pow(c, 2.2) * stripe * (0.52 + 0.48 * across) * (0.45 + 0.55 * down) * 1.34;
            // (Never quite black: there's a light on it.)
            c = mix(c, pow(saturate(lit + 0.003), 1 / 2.2), strength);
        }
        return float4(c, 1);
    }
    """
}
