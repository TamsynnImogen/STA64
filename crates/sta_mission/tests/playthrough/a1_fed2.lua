-- Armada I, Federation 2: the escorts engage incoming ships and keep the mission's
-- protected craft close to the starbase. The plan notes each enemy unit when first
-- seen ("first") and when it has left that point ("acted").
local first, acted = {}, {}
local function armed()
  local o = {}
  for _, u in ipairs(units{mine = true}) do
    if u.maxhull > 0 and not u.building and not u.odf:find("const") and not u.odf:find("base") then o[#o + 1] = u end
  end
  return o
end
wait_until(control, 300)
while true do
  local foes = units{enemy = true}
  for _, f in ipairs(foes) do
    if not first[f.id] then
      first[f.id] = { x = f.x, z = f.z }
      note("first " .. f.id)
    end
    local p = first[f.id]
    if not acted[f.id] and math.abs(f.x - p.x) + math.abs(f.z - p.z) > 100 then
      acted[f.id] = true
      note("acted " .. f.id)
    end
  end
  local bases = {}
  for _, s in ipairs(units{mine = true}) do
    if s.starbase then bases[#bases + 1] = s end
  end
  for _, s in ipairs(armed()) do
    local f = nearest(s, foes)
    if f then
      if s.special_forces then
        local base, distance = nearest(s, bases)
        if base and distance > 220 then
          local approach = 175 / distance
          move(s, base.x + approach * (s.x - base.x), base.z + approach * (s.z - base.z))
        end
      else
        attack(s, f)
      end
    end
  end
  wait(10)
end
