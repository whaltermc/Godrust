//! POD command streams for draw and compute lists. The C++ side records list
//! commands into a growable byte buffer (no FFI per command) and submits the
//! whole stream once per list; this module parses it back into wgpu calls.

pub const CMD_BIND_RENDER_PIPELINE: u16 = 0;
pub const CMD_BIND_UNIFORM_SET: u16 = 1;
pub const CMD_BIND_VERTEX_ARRAY: u16 = 2;
pub const CMD_BIND_INDEX_ARRAY: u16 = 3;
pub const CMD_SET_BLEND_CONSTANTS: u16 = 4;
pub const CMD_SET_LINE_WIDTH: u16 = 5;
pub const CMD_SET_PUSH_CONSTANT: u16 = 6;
pub const CMD_DRAW: u16 = 7;
pub const CMD_ENABLE_SCISSOR: u16 = 8;
pub const CMD_DISABLE_SCISSOR: u16 = 9;

pub const CMD_BIND_COMPUTE_PIPELINE: u16 = 16;
pub const CMD_COMPUTE_DISPATCH: u16 = 17;
pub const CMD_COMPUTE_DISPATCH_INDIRECT: u16 = 18;
pub const CMD_COMPUTE_ADD_BARRIER: u16 = 19;

/// Header of every command: u16 opcode + u16 payload size in bytes.
pub const CMD_HEADER_SIZE: usize = 4;

/// Parsed, driver-neutral list command.
#[derive(Debug, Clone)]
pub enum ListCommand {
    BindRenderPipeline(u64),
    BindUniformSet {
        index: u32,
        set: u64,
    },
    BindVertexArray(u64),
    BindIndexArray(u64),
    SetBlendConstants([f32; 4]),
    SetLineWidth(f32),
    SetPushConstant {
        data: Vec<u8>,
    },
    Draw {
        use_indices: bool,
        instances: u32,
        procedural_vertices: u32,
    },
    EnableScissor {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    },
    DisableScissor,
    BindComputePipeline(u64),
    Dispatch {
        x: u32,
        y: u32,
        z: u32,
    },
    DispatchIndirect {
        buffer: u64,
        offset: u64,
    },
    AddBarrier,
}

/// Parse a command stream produced by the C++ side.
pub fn parse_stream(data: &[u8]) -> Result<Vec<ListCommand>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() {
        if pos + CMD_HEADER_SIZE > data.len() {
            return Err(format!("truncated command header at {}", pos));
        }
        let op = u16::from_le_bytes([data[pos], data[pos + 1]]);
        let size = u16::from_le_bytes([data[pos + 2], data[pos + 3]]) as usize;
        pos += CMD_HEADER_SIZE;
        if pos + size > data.len() {
            return Err(format!("truncated command payload at {}", pos));
        }
        let p = &data[pos..pos + size];
        let cmd = match op {
            CMD_BIND_RENDER_PIPELINE => ListCommand::BindRenderPipeline(read_u64(p, 0)?),
            CMD_BIND_UNIFORM_SET => ListCommand::BindUniformSet {
                index: read_u32(p, 0)?,
                set: read_u64(p, 4)?,
            },
            CMD_BIND_VERTEX_ARRAY => ListCommand::BindVertexArray(read_u64(p, 0)?),
            CMD_BIND_INDEX_ARRAY => ListCommand::BindIndexArray(read_u64(p, 0)?),
            CMD_SET_BLEND_CONSTANTS => ListCommand::SetBlendConstants([
                read_f32(p, 0)?,
                read_f32(p, 4)?,
                read_f32(p, 8)?,
                read_f32(p, 12)?,
            ]),
            CMD_SET_LINE_WIDTH => ListCommand::SetLineWidth(read_f32(p, 0)?),
            CMD_SET_PUSH_CONSTANT => ListCommand::SetPushConstant { data: p.to_vec() },
            CMD_DRAW => ListCommand::Draw {
                use_indices: read_u32(p, 0)? != 0,
                instances: read_u32(p, 4)?,
                procedural_vertices: read_u32(p, 8)?,
            },
            CMD_ENABLE_SCISSOR => ListCommand::EnableScissor {
                x: read_i32(p, 0)?,
                y: read_i32(p, 4)?,
                w: read_i32(p, 8)?,
                h: read_i32(p, 12)?,
            },
            CMD_DISABLE_SCISSOR => ListCommand::DisableScissor,
            CMD_BIND_COMPUTE_PIPELINE => ListCommand::BindComputePipeline(read_u64(p, 0)?),
            CMD_COMPUTE_DISPATCH => ListCommand::Dispatch {
                x: read_u32(p, 0)?,
                y: read_u32(p, 4)?,
                z: read_u32(p, 8)?,
            },
            CMD_COMPUTE_DISPATCH_INDIRECT => ListCommand::DispatchIndirect {
                buffer: read_u64(p, 0)?,
                offset: read_u64(p, 8)?,
            },
            CMD_COMPUTE_ADD_BARRIER => ListCommand::AddBarrier,
            other => return Err(format!("unknown command opcode {}", other)),
        };
        out.push(cmd);
        pos += size;
    }
    Ok(out)
}

fn read_u32(p: &[u8], off: usize) -> Result<u32, String> {
    if off + 4 > p.len() {
        return Err("payload too small".into());
    }
    Ok(u32::from_le_bytes([
        p[off],
        p[off + 1],
        p[off + 2],
        p[off + 3],
    ]))
}

fn read_i32(p: &[u8], off: usize) -> Result<i32, String> {
    Ok(read_u32(p, off)? as i32)
}

fn read_u64(p: &[u8], off: usize) -> Result<u64, String> {
    if off + 8 > p.len() {
        return Err("payload too small".into());
    }
    let mut b = [0u8; 8];
    b.copy_from_slice(&p[off..off + 8]);
    Ok(u64::from_le_bytes(b))
}

fn read_f32(p: &[u8], off: usize) -> Result<f32, String> {
    Ok(f32::from_bits(read_u32(p, off)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(op: u16, payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&op.to_le_bytes());
        v.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn roundtrip_draw_stream() {
        let mut s = Vec::new();
        s.extend(cmd(CMD_BIND_RENDER_PIPELINE, &7u64.to_le_bytes()));
        let mut p1 = Vec::new();
        p1.extend(2u32.to_le_bytes());
        p1.extend(9u64.to_le_bytes());
        s.extend(cmd(CMD_BIND_UNIFORM_SET, &p1));
        s.extend(cmd(CMD_SET_PUSH_CONSTANT, &[1u8, 2, 3, 4]));
        let mut p2 = Vec::new();
        p2.extend(1u32.to_le_bytes());
        p2.extend(3u32.to_le_bytes());
        p2.extend(0u32.to_le_bytes());
        s.extend(cmd(CMD_DRAW, &p2));
        let mut p3 = Vec::new();
        for v in [1i32, 2, 300, 400] {
            p3.extend(v.to_le_bytes());
        }
        s.extend(cmd(CMD_ENABLE_SCISSOR, &p3));

        let cmds = parse_stream(&s).unwrap();
        assert_eq!(cmds.len(), 5);
        match &cmds[0] {
            ListCommand::BindRenderPipeline(id) => assert_eq!(*id, 7),
            _ => panic!("wrong cmd"),
        }
        match &cmds[1] {
            ListCommand::BindUniformSet { index, set } => {
                assert_eq!(*index, 2);
                assert_eq!(*set, 9);
            }
            _ => panic!("wrong cmd"),
        }
        match &cmds[2] {
            ListCommand::SetPushConstant { data } => assert_eq!(data, &[1, 2, 3, 4]),
            _ => panic!("wrong cmd"),
        }
        match &cmds[3] {
            ListCommand::Draw {
                use_indices,
                instances,
                procedural_vertices,
            } => {
                assert!(use_indices);
                assert_eq!(*instances, 3);
                assert_eq!(*procedural_vertices, 0);
            }
            _ => panic!("wrong cmd"),
        }
        match &cmds[4] {
            ListCommand::EnableScissor { w, h, .. } => {
                assert_eq!(*w, 300);
                assert_eq!(*h, 400);
            }
            _ => panic!("wrong cmd"),
        }
    }

    #[test]
    fn rejects_unknown_opcode() {
        let s = cmd(999, &[0u8; 8]);
        assert!(parse_stream(&s).is_err());
    }

    #[test]
    fn rejects_truncated() {
        assert!(parse_stream(&[0, 0]).is_err());
        let s = cmd(CMD_BIND_VERTEX_ARRAY, &[1u8, 2, 3]);
        assert!(parse_stream(&s).is_err());
    }
}
