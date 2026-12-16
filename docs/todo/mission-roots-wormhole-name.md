# Roots wormholes answer their display name to scripts (#2139)

- [ ] The map reader trims blanks around an object's name buffer and decodes it as UTF-8 (invalid bytes replaced); the original keeps the buffer's bytes as written. Keep the raw text for wormhole names if a mod's map relies on it. (#2028)
