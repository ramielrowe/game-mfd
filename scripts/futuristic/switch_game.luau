-- Futuristic's page to choose a game. There is only one so far.

local F = require("futuristic")

return {
  buttons = function(seen)
    return F.tabs(seen, {
      L1 = { page = seen.last.game, rests = true, kind = "once", name = "Star\nCitizen" },
      T1 = { page = "all_pages", kind = "page", open = true, name = "Switch\ngame" },
    })
  end,
  draw = F.keys,
  center = function(g, seen)
    F.say(g, F.colors(seen), 296, "Pick a game", "It opens on the page you had")
  end,
}
