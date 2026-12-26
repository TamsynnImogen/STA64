# PR #2883: Display of dark backgrounds

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Background camera in the Stock post-processing look | All using this look | the background pass kept the renderer's default tone mapping while the main view used the stock setting | the background has no tone mapping or dithering, including when drawing additive star layers | original Roots draws black sky texels as black, measured with a mounted mod |
