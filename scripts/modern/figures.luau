-- How Modern writes figures.

local F = {}

local function whole(x) return (math.modf(x)) end

-- With commas.
function F.thousands(n)
  local digits = string.format("%d", math.abs(n))
  local text = string.gsub(string.reverse(string.gsub(string.reverse(digits), "(%d%d%d)", "%1,")), "^,", "")
  return (if n < 0 then "-" else "") .. text
end

-- An amount in at most four characters. It is made shorter, never cut: without its last digit
-- it is another amount.
function F.short(n)
  if n < 1000 then return string.format("%d", n) end
  if n < 9950 then return string.format("%d.%dK", (n + 50) // 100 // 10, (n + 50) // 100 % 10) end
  if n < 999500 then return string.format("%dK", (n + 500) // 1000) end
  if n < 999500000 then return string.format("%dM", (n + 500000) // 1000000) end
  return string.format("%dB", (n // 1000000 + 500) // 1000)
end

-- A price, in full up to 99,999,999.
function F.money(n)
  return if math.abs(n) < 1e8 then F.thousands(n) else F.thousands(math.round(n / 1e6)) .. "M"
end

-- A speed and its unit. Quantum travel is measured in thousands of kilometres a second.
function F.speed(m)
  if math.abs(m) < 10000 then return F.thousands(m), "M/S" end
  if math.abs(m) < 1000000 then return F.thousands(whole(m / 1000)), "KM/S" end
  return string.format("%d", whole(m / 1000000)), "MM/S"
end

-- A height and its unit.
function F.height(m)
  if math.abs(m) < 10000 then return F.thousands(m), "M" end
  if math.abs(m) < 100000 then return string.format("%.1f", m / 1000), "KM" end
  return F.thousands(whole(m / 1000)), "KM"
end

-- A distance through space.
function F.distance(m)
  if m >= 1e9 then return string.format("%.1f GM", m / 1e9) end
  if m >= 1e6 then return string.format("%.0f MM", m / 1e6) end
  return string.format("%.0f KM", m / 1e3)
end

-- Minutes and seconds, or hours, minutes and seconds.
function F.clock(s)
  if s < 3600 then return string.format("%d:%02d", s // 60, s % 60) end
  return string.format("%d:%02d:%02d", s // 3600, s // 60 % 60, s % 60)
end

return F
