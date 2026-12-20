# lipos-wgpu

GPU `Canvas` and `Renderer` backend for [Lipos](../lipos) built on `wgpu`
(DX12, Metal, Vulkan).

- `forbid(unsafe_code)` and `std`-only (desktop/headless).
- Keeps a persistent `Bgra8Unorm` frame texture (with `Bgra8UnormSrgb` view
  support for sRGB swapchains) so partial damage repaints preserve untouched
  pixels without sRGB double-encoding.
- Matches the CPU `FramebufferCanvas` rasterizer on shapes, lines, gradients,
  shadows, text, bitmaps, clips, opacity groups, transformed layers, vector
  paths, and 2D meshes/sprites.
