# SOD texture alpha cuts a hull only under an alpha-tested texture material (PR #2128)

## Follow-ups

- [ ] `render::hulls::cutout_gpu` (`STA64_GPU_TESTS=1`): now builds its cut-out part from a mask material; not confirmed on a machine where the GPU tests capture a frame (on the machine this was written on, every GPU test stops before its first assertion).
