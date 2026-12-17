-- Runs inside `rex do -e` so every API call shares one Rex connection and one
-- process per host. Returns raw terminal-block data; Rust resolves agents.
-- A connection must be attached to a session before per-session methods work,
-- so each session is attached (which also yields its view) and detached again.
local out = { sessions = {} }
local listed = rex.call("session.list")
if not listed or type(listed.sessions) ~= "table" then
  return out
end

for _, sess in ipairs(listed.sessions) do
  local attached = rex.call("session.attach", { session_id = sess.session_id })
  local view = attached and attached.view
  if view and type(view.windows) == "table" then
    local s = {
      session_id = sess.session_id,
      label = view.label or sess.label,
      active_window_id = view.active_window_id,
      windows = {},
    }
    for _, win in ipairs(view.windows) do
      local w = {
        window_id = win.window_id,
        label = win.label,
        focused_block_id = win.focused_block_id,
        blocks = {},
      }
      if type(win.layers) == "table" then
        for _, layer in ipairs(win.layers) do
          if type(layer.blocks) == "table" then
            for _, blk in ipairs(layer.blocks) do
              if blk.creator_name == "com.superlogical.terminal" then
                local function call(method)
                  return rex.call("block.method", {
                    session_id = sess.session_id,
                    block_id = blk.block_id,
                    method = method,
                    args = {},
                  })
                end
                table.insert(w.blocks, {
                  block_id = blk.block_id,
                  label = blk.label,
                  process = call("process"),
                  program_status = call("program_status"),
                  terminal_title = call("title"),
                })
              end
            end
          end
        end
      end
      table.insert(s.windows, w)
    end
    table.insert(out.sessions, s)
  end
  rex.call("session.detach", { session_id = sess.session_id })
end

return out
