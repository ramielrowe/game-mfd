-- Lists with a line. The app keeps where the line is, and a button says where to put it:
-- `choose = Lists.step("goods", trade.goods, trade.line, 1)`.

local Lists = {}

-- The item at `line`, or the last one before it that there is. nil in an empty list.
function Lists.at(list, items, line)
  if #items == 0 then return nil end
  return { list = list, id = items[math.clamp(line, 1, #items)].id }
end

-- So many lines on. If what is `chosen` is gone from the list, first back to the line.
function Lists.step(list, items, line, by, chosen)
  local on = items[line]
  if chosen and on and on.id ~= chosen then by = 0 end
  return Lists.at(list, items, line + by)
end

-- The top of the page so many pages of `lines` on. nil if there is no other page.
function Lists.turn(list, items, line, by, lines)
  local page = (line - 1) // lines
  local to = math.clamp(page + by, 0, math.max(#items - 1, 0) // lines)
  return if to == page then nil else Lists.at(list, items, to * lines + 1)
end

return Lists
