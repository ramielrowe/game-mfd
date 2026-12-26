-- What all pages of Futuristic share, with other colors. The names of all colors are at the top
-- of the app's own file.

local F = require("futuristic/futuristic")

local OURS = {
  night = {
    plate = 0x1c322b, tab = 0x3a7a63, live = 0x0f8a5f, tide = 0x0a4d36, run = 0x0f8a5f, run_lit = 0x0b6b49,
  },
  day = {
    plate = 0xdcefe6, tab = 0x2c6b54, live = 0x0b7a53, tide = 0xb5e8d5, run = 0x8fd9bd, run_lit = 0x4fb892,
  },
}

-- Both sets are made once, and not for each picture.
local sets = {}
for look, ours in OURS do
  sets[look] = table.clone(F.colors({ look = look }))
  for name, color in ours do sets[look][name] = color end
end

function F.colors(seen) return sets[seen.look] end

return F
