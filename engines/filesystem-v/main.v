module main

import os
import time
import x.json2

const proto_version = 1
const copy_chunk_bytes = 65536

struct JsonReq {
	v    int
	id   u64
	cmd  string
	path string
	src  string
	dst  string
}

fn json_esc(s string) string {
	mut out := s.replace('\\', '\\\\')
	out = out.replace('"', '\\"')
	out = out.replace('\n', '\\n')
	out = out.replace('\r', '\\r')
	out = out.replace('\t', '\\t')
	return out
}

fn emit(line string) {
	println(line)
	flush_stdout()
}

fn emit_ok(id u64, message string) {
	emit('{"v":${proto_version},"id":${id},"type":"ok","message":"${json_esc(message)}"}')
}

fn emit_err(id u64, code string, message string) {
	emit('{"v":${proto_version},"id":${id},"type":"error","code":"${json_esc(code)}","message":"${json_esc(message)}"}')
}

fn emit_event(id u64, kind string, phase string, completed u64, total u64, rate_bps u64) {
	ts := u64(time.now().unix_milli())
	emit('{"v":${proto_version},"id":${id},"type":"event","operation_id":${id},"kind":"${json_esc(kind)}","phase":"${json_esc(phase)}","completed_units":${completed},"total_units":${total},"rate_bps":${rate_bps},"timestamp_ms":${ts}}')
}

fn format_modified(sec i64) string {
	if sec <= 0 {
		return 'Unknown'
	}
	t := time.unix(sec)
	return '${t.year:04d}-${t.month:02d}-${t.day:02d} ${t.hour:02d}:${t.minute:02d}'
}

fn parent_path_of(p string) string {
	norm := os.real_path(p)
	// Windows drive root like C:\ has no parent
	if norm.len <= 3 && norm.len >= 2 && norm[1] == `:` {
		return ''
	}
	par := os.dir(norm)
	if par == norm {
		return ''
	}
	return par
}

fn handle_drives(id u64) {
	mut items := []string{}
	for code := u8(`C`); code <= u8(`Z`); code++ {
		letter := rune(code).str()
		root := '${letter}:\\'
		if os.exists(root) {
			items << '{"path":"${json_esc(root)}","label":"Drive (${letter}:)"}'
		}
	}
	emit('{"v":${proto_version},"id":${id},"type":"drives","items":[${items.join(",")}]}')
}

fn handle_list(id u64, target string) {
	raw_path := if target.len == 0 { os.getwd() } else { target }
	if !os.exists(raw_path) {
		emit_err(id, 'not_found', 'path does not exist: ${raw_path}')
		return
	}
	if !os.is_dir(raw_path) {
		emit_err(id, 'not_dir', 'path is not a directory: ${raw_path}')
		return
	}
	names := os.ls(raw_path) or {
		emit_err(id, 'io_error', err.msg())
		return
	}
	mut dirs := []string{}
	mut files := []string{}
	for name in names {
		full := os.join_path(raw_path, name)
		is_d := os.is_dir(full)
		mut size := u64(0)
		mut mtime := i64(0)
		st := os.stat(full) or {
			os.Stat{}
		}
		if !is_d {
			size = u64(st.size)
		}
		mtime = st.mtime
		ext := if is_d { '' } else { os.file_ext(name).trim_left('.') }
		mod_s := format_modified(mtime)
		obj := '{"name":"${json_esc(name)}","path":"${json_esc(full)}","is_dir":${is_d},"size_bytes":${size},"ext":"${json_esc(ext)}","modified":"${json_esc(mod_s)}"}'
		if is_d {
			dirs << obj
		} else {
			files << obj
		}
	}
	mut all := []string{cap: dirs.len + files.len}
	all << dirs
	all << files
	par := parent_path_of(raw_path)
	emit('{"v":${proto_version},"id":${id},"type":"entries","path":"${json_esc(raw_path)}","parent":"${json_esc(par)}","items":[${all.join(",")}]}')
}

fn handle_mkdir(id u64, target string) {
	if target.len == 0 {
		emit_err(id, 'bad_arg', 'missing path')
		return
	}
	emit_event(id, 'mkdir', 'preparing', 0, 1, 0)
	os.mkdir_all(target) or {
		emit_event(id, 'mkdir', 'failed', 0, 1, 0)
		emit_err(id, 'io_error', err.msg())
		return
	}
	emit_event(id, 'mkdir', 'completed', 1, 1, 0)
	emit_ok(id, 'created ${target}')
}

fn handle_delete(id u64, target string) {
	if target.len == 0 {
		emit_err(id, 'bad_arg', 'missing path')
		return
	}
	if !os.exists(target) {
		emit_event(id, 'delete', 'failed', 0, 1, 0)
		emit_err(id, 'not_found', 'path does not exist')
		return
	}
	if os.is_dir(target) {
		// Delete is deliberately non-recursive. A file manager must not silently
		// destroy a populated directory through its ordinary Delete command.
		os.rmdir(target) or {
			emit_event(id, 'delete', 'failed', 0, 1, 0)
			emit_err(id, 'io_error', err.msg())
			return
		}
	} else {
		os.rm(target) or {
			emit_event(id, 'delete', 'failed', 0, 1, 0)
			emit_err(id, 'io_error', err.msg())
			return
		}
	}
	emit_event(id, 'delete', 'completed', 1, 1, 0)
	emit_ok(id, 'deleted ${target}')
}

fn handle_copy_file(id u64, kind string, src string, dst string) bool {
	if !os.exists(src) {
		emit_event(id, kind, 'failed', 0, 0, 0)
		emit_err(id, 'not_found', 'source not found: ${src}')
		return false
	}
	if os.is_dir(src) {
		emit_event(id, kind, 'preparing', 0, 0, 0)
		os.cp_all(src, dst, true) or {
			emit_event(id, kind, 'failed', 0, 0, 0)
			emit_err(id, 'io_error', err.msg())
			return false
		}
		emit_event(id, kind, 'completed', 1, 1, 0)
		emit_ok(id, 'copied dir ${dst}')
		return true
	}
	if os.exists(dst) {
		emit_event(id, kind, 'failed', 0, 0, 0)
		emit_err(id, 'already_exists', 'destination already exists: ${dst}')
		return false
	}
	if os.is_dir(dst) {
		emit_event(id, kind, 'failed', 0, 0, 0)
		emit_err(id, 'is_directory', 'destination is a directory: ${dst}')
		return false
	}
	total := u64(os.file_size(src))
	emit_event(id, kind, 'preparing', 0, total, 0)
	mut rf := os.open(src) or {
		emit_event(id, kind, 'failed', 0, total, 0)
		emit_err(id, 'io_error', err.msg())
		return false
	}
	defer {
		rf.close()
	}
	mut wf := os.create(dst) or {
		emit_event(id, kind, 'failed', 0, total, 0)
		emit_err(id, 'io_error', err.msg())
		return false
	}
	defer {
		wf.close()
	}

	mut buf := []u8{len: copy_chunk_bytes}
	mut done := u64(0)
	start_ms := time.now().unix_milli()
	for {
		n := rf.read(mut buf) or {
			// V's Windows file reader can report EOF as an error when the
			// file length is an exact multiple of the buffer size.
			if done >= total {
				break
			}
			emit_event(id, kind, 'failed', done, total, 0)
			emit_err(id, 'io_error', err.msg())
			return false
		}
		if n <= 0 {
			break
		}
		wf.write(buf[..n]) or {
			emit_event(id, kind, 'failed', done, total, 0)
			emit_err(id, 'io_error', err.msg())
			return false
		}
		done += u64(n)
		elapsed_ms := u64((time.now().unix_milli() - start_ms))
		rate := if elapsed_ms > 0 { done * 1000 / elapsed_ms } else { done * 1000 }
		emit_event(id, kind, 'running', done, total, rate)
	}
	elapsed_ms := u64((time.now().unix_milli() - start_ms))
	rate := if elapsed_ms > 0 { done * 1000 / elapsed_ms } else { done * 1000 }
	emit_event(id, kind, 'completed', done, total, rate)
	emit_ok(id, 'copied ${done} bytes to ${dst}')
	return true
}

fn handle_move(id u64, src string, dst string) {
	if !os.exists(src) {
		emit_event(id, 'move', 'failed', 0, 0, 0)
		emit_err(id, 'not_found', 'source not found: ${src}')
		return
	}
	if os.exists(dst) {
		emit_event(id, 'move', 'failed', 0, 0, 0)
		emit_err(id, 'already_exists', 'destination already exists: ${dst}')
		return
	}
	total := if os.is_dir(src) { u64(1) } else { u64(os.file_size(src)) }
	emit_event(id, 'move', 'preparing', 0, total, 0)
	os.mv(src, dst) or {
		// Cross-volume fallback: chunked copy + remove
		if handle_copy_file(id, 'move', src, dst) {
			if os.is_dir(src) {
				os.rmdir_all(src) or {
					emit_event(id, 'move', 'failed', total, total, 0)
					emit_err(id, 'io_error', err.msg())
					return
				}
			} else {
				os.rm(src) or {
					emit_event(id, 'move', 'failed', total, total, 0)
					emit_err(id, 'io_error', err.msg())
					return
				}
			}
		}
		return
	}
	emit_event(id, 'move', 'completed', total, total, 0)
	emit_ok(id, 'moved ${src} -> ${dst}')
}

fn handle_rename(id u64, src string, dst string) {
	if !os.exists(src) {
		emit_event(id, 'rename', 'failed', 0, 0, 0)
		emit_err(id, 'not_found', 'source not found: ${src}')
		return
	}
	if os.exists(dst) {
		emit_event(id, 'rename', 'failed', 0, 0, 0)
		emit_err(id, 'already_exists', 'destination already exists: ${dst}')
		return
	}
	emit_event(id, 'rename', 'preparing', 0, 1, 0)
	os.mv(src, dst) or {
		emit_event(id, 'rename', 'failed', 0, 1, 0)
		emit_err(id, 'io_error', err.msg())
		return
	}
	emit_event(id, 'rename', 'completed', 1, 1, 0)
	emit_ok(id, 'renamed ${src} -> ${dst}')
}

fn handle_json_line(line string) bool {
	trimmed := line.trim_space()
	if trimmed.len == 0 {
		return true
	}
	req := json2.decode[JsonReq](trimmed) or {
		emit_err(0, 'bad_json', err.msg())
		return true
	}
	match req.cmd {
		'ping' { emit_ok(req.id, 'pong v${proto_version}') }
		'drives' { handle_drives(req.id) }
		'list' { handle_list(req.id, req.path) }
		'mkdir' { handle_mkdir(req.id, req.path) }
		'delete' { handle_delete(req.id, req.path) }
		'copy' { handle_copy_file(req.id, 'copy', req.src, req.dst) }
		'move' { handle_move(req.id, req.src, req.dst) }
		'rename' { handle_rename(req.id, req.src, req.dst) }
		'quit' {
			emit_ok(req.id, 'bye')
			return false
		}
		else { emit_err(req.id, 'unknown_cmd', 'unknown cmd: ${req.cmd}') }
	}
	return true
}

fn main() {
	args := os.args[1..]
	if args.len > 0 {
		match args[0] {
			'--ping' {
				emit_ok(1, 'pong v${proto_version}')
				return
			}
			'--drives' {
				handle_drives(1)
				return
			}
			'--list' {
				p := if args.len > 1 { args[1] } else { os.getwd() }
				handle_list(1, p)
				return
			}
			'--mkdir' {
				if args.len > 1 {
					handle_mkdir(1, args[1])
				} else {
					emit_err(1, 'bad_arg', 'missing path')
				}
				return
			}
			'--delete' {
				if args.len > 1 {
					handle_delete(1, args[1])
				} else {
					emit_err(1, 'bad_arg', 'missing path')
				}
				return
			}
			'--copy' {
				if args.len > 2 {
					handle_copy_file(1, 'copy', args[1], args[2])
				} else {
					emit_err(1, 'bad_arg', 'missing src/dst')
				}
				return
			}
			'--move' {
				if args.len > 2 {
					handle_move(1, args[1], args[2])
				} else {
					emit_err(1, 'bad_arg', 'missing src/dst')
				}
				return
			}
			'--rename' {
				if args.len > 2 {
					handle_rename(1, args[1], args[2])
				} else {
					emit_err(1, 'bad_arg', 'missing src/dst')
				}
				return
			}
			else {}
		}
	}
	// Persistent JSON-lines stdio IPC loop
	for {
		line := os.get_raw_line()
		if line.len == 0 {
			break
		}
		if !handle_json_line(line) {
			break
		}
	}
}
