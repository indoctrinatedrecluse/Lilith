module main

import os
import time
import x.json2
import crypto.sha256
import strconv

const proto_version = 1
const copy_chunk_bytes = 65536

struct JsonReq {
	v    int
	id   u64
	cmd  string
	path string
	src  string
	dst  string
	query string
}

fn archive_tool() string {
	return os.find_abs_path_of_executable('tar.exe') or { '' }
}

fn archive_command(args []string) !(string, int, string) {
	tool := archive_tool()
	if tool.len == 0 {
		return error('Windows tar.exe (libarchive) was not found on PATH')
	}
	mut p := os.new_process(tool)
	p.set_args(args)
	p.use_stdio_ctl = true
	p.run()
	stdout := p.stdout_slurp()
	stderr := p.stderr_slurp()
	p.wait()
	code := p.code
	p.close()
	return stdout, code, stderr
}

fn archive_paths_safe(listing string) bool {
	for raw in listing.split_into_lines() {
		item := raw.trim_space().replace('\\', '/')
		if item.len == 0 || item.starts_with('/') {
			return false
		}
		// Reject Windows drive prefixes, UNC/extended prefixes (\\?\), and NTFS ADS streams (file:stream).
		if item.contains(':') {
			return false
		}
		for b in item.bytes() {
			if b < 0x20 {
				return false
			}
		}
		for part in item.split('/') {
			if part == '..' {
				return false
			}
		}
	}
	return true
}

fn archive_verbose_safe(verbose string) bool {
	for row in verbose.split_into_lines() {
		trimmed := row.trim_space()
		if trimmed.len == 0 {
			continue
		}
		if trimmed[0] != `-` && trimmed[0] != `d` {
			return false
		}
		if trimmed.contains(' -> ') || trimmed.contains(' link to ') {
			return false
		}
	}
	return true
}

fn handle_archive_list(id u64, archive string) {
	if !os.exists(archive) || os.is_dir(archive) {
		emit_err(id, 'not_found', 'archive file not found')
		return
	}
	out, code, stderr := archive_command(['-tf', archive]) or {
		emit_err(id, 'archive_unavailable', err.msg())
		return
	}
	if code != 0 {
		emit_err(id, 'archive_error', stderr.trim_space())
		return
	}
	if !archive_paths_safe(out) {
		emit_err(id, 'unsafe_archive', 'archive contains an absolute or traversal path')
		return
	}
	mut items := []string{}
	for item in out.split_into_lines() {
		if item.trim_space().len > 0 {
			items << '"${json_esc(item)}"'
		}
	}
	emit('{"v":${proto_version},"id":${id},"type":"archive_entries","items":[${items.join(",")}]}' )
}

fn handle_archive_extract(id u64, archive string, destination string) {
	if !os.exists(archive) || os.is_dir(archive) {
		emit_err(id, 'not_found', 'archive file not found')
		return
	}
	if os.exists(destination) {
		emit_err(id, 'already_exists', 'extraction destination must not already exist')
		return
	}
	listing, list_code, list_err := archive_command(['-tf', archive]) or {
		emit_err(id, 'archive_unavailable', err.msg())
		return
	}
	if list_code != 0 {
		emit_err(id, 'archive_error', list_err.trim_space())
		return
	}
	if !archive_paths_safe(listing) {
		emit_err(id, 'unsafe_archive', 'archive contains an absolute or traversal path')
		return
	}
	verbose, verbose_code, verbose_err := archive_command(['-tvf', archive]) or {
		emit_err(id, 'archive_unavailable', err.msg())
		return
	}
	if verbose_code != 0 {
		emit_err(id, 'archive_error', verbose_err.trim_space())
		return
	}
	if !archive_verbose_safe(verbose) {
		emit_err(id, 'unsafe_archive', 'archive links and special files are not extracted')
		return
	}
	total_entries := u64(listing.split_into_lines().filter(it.trim_space().len > 0).len)
	emit_event(id, 'extract', 'preparing', 0, total_entries, 0)
	os.mkdir_all(destination) or {
		emit_event(id, 'extract', 'failed', 0, total_entries, 0)
		emit_err(id, 'io_error', err.msg())
		return
	}
	emit_event(id, 'extract', 'running', 0, total_entries, 0)
	_, code, stderr := archive_command(['-xf', archive, '-C', destination]) or {
		os.rmdir_all(destination) or {}
		emit_event(id, 'extract', 'failed', 0, total_entries, 0)
		emit_err(id, 'archive_unavailable', err.msg())
		return
	}
	if code != 0 {
		os.rmdir_all(destination) or {}
		emit_event(id, 'extract', 'failed', 0, total_entries, 0)
		emit_err(id, 'archive_error', stderr.trim_space())
		return
	}
	emit_event(id, 'extract', 'completed', total_entries, total_entries, 0)
	emit_ok(id, 'extracted archive to ${destination}')
}

struct IndexEntry {
	path string
	name string
	is_dir bool
	size_bytes u64
	modified_unix i64
	ext string
}

fn json_esc(s string) string {
	hex := '0123456789abcdef'
	mut out := []u8{cap: s.len + 8}
	for b in s.bytes() {
		match b {
			`\\` { out << `\\`; out << `\\` }
			`"` { out << `\\`; out << `"` }
			`\n` { out << `\\`; out << `n` }
			`\r` { out << `\\`; out << `r` }
			`\t` { out << `\\`; out << `t` }
			`\b` { out << `\\`; out << `b` }
			`\f` { out << `\\`; out << `f` }
			else {
				if b < 0x20 {
					out << `\\`; out << `u`; out << `0`; out << `0`
					out << hex[(b >> 4) & 0x0f]
					out << hex[b & 0x0f]
				} else {
					out << b
				}
			}
		}
	}
	return out.bytestr()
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

fn parse_size_filter(raw string) u64 {
	value := raw.to_lower()
	mut multiplier := u64(1)
	mut number := value
	if value.ends_with("kb") {
		multiplier = 1024
		number = value[..value.len - 2]
	} else if value.ends_with("mb") {
		multiplier = 1024 * 1024
		number = value[..value.len - 2]
	} else if value.ends_with("gb") {
		multiplier = 1024 * 1024 * 1024
		number = value[..value.len - 2]
	}
	return strconv.parse_uint(number, 10, 64) or { 0 } * multiplier
}

fn contains_folded(value string, needle string) bool {
	return value.to_lower().contains(needle.to_lower())
}

fn matches_index_query(entry IndexEntry, query string) bool {
	for raw_token in query.split(' ') {
		token := raw_token.trim_space().to_lower()
		if token.len == 0 {
			continue
		}
		if token.starts_with('name:') {
			if !contains_folded(entry.name, token[5..]) { return false }
		} else if token.starts_with('path:') {
			if !contains_folded(entry.path, token[5..]) { return false }
		} else if token.starts_with('ext:') {
			if entry.ext.to_lower() != token[4..].trim_left('.') { return false }
		} else if token.starts_with('type:') {
			kind := token[5..]
			matches := match kind {
				'folder' { entry.is_dir }
				'archive' { entry.ext.to_lower() in ['zip', '7z', 'rar', 'tar', 'gz', 'tgz', 'bz2', 'xz', 'zst', 'cab', 'iso'] }
				'image' { entry.ext.to_lower() in ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff', 'exr'] }
				'document' { !entry.is_dir && entry.ext.to_lower() in ['txt', 'md', 'pdf', 'doc', 'docx', 'rtf', 'odt'] }
				'3d' { !entry.is_dir && entry.ext.to_lower() in ['obj', 'fbx', 'glb', 'gltf', 'blend', 'stl', 'usd', 'usdz'] }
				else { false }
			}
			if !matches { return false }
		} else if token.starts_with('size>=') {
			if entry.size_bytes < parse_size_filter(token[6..]) { return false }
		} else if token.starts_with('size<=') {
			if entry.size_bytes > parse_size_filter(token[6..]) { return false }
		} else if token.starts_with('size>') {
			if entry.size_bytes <= parse_size_filter(token[5..]) { return false }
		} else if token.starts_with('size<') {
			if entry.size_bytes >= parse_size_filter(token[5..]) { return false }
		} else if token.starts_with('size=') {
			if entry.size_bytes != parse_size_filter(token[5..]) { return false }
		} else if !contains_folded(entry.name, token) && !contains_folded(entry.path, token) {
			return false
		}
	}
	return true
}

fn handle_index(id u64, root string, index_path string) {
	if root.len == 0 || index_path.len == 0 {
		emit_err(id, 'bad_arg', 'index requires root path and index path')
		return
	}
	if !os.is_dir(root) {
		emit_err(id, 'not_dir', 'index root is not a directory: ${root}')
		return
	}
	if os.dir(index_path).len > 0 {
		os.mkdir_all(os.dir(index_path)) or {
			emit_err(id, 'io_error', err.msg())
			return
		}
	}
	index_abs := os.real_path(index_path)
	temp_path := '${index_abs}.tmp-${id}'
	mut out := os.create(temp_path) or {
		emit_err(id, 'io_error', err.msg())
		return
	}
	root_abs := os.real_path(root)
	mut pending := [root_abs]
	mut visited_dirs := map[string]bool{}
	visited_dirs[root_abs.to_lower()] = true
	mut count := u64(0)
	mut skipped := u64(0)
	mut failed := ''
	for pending.len > 0 {
		current := pending.pop()
		children := os.ls(current) or {
			skipped++
			continue
		}
		for name in children {
			full := os.join_path(current, name)
			if full == index_abs || full == temp_path { continue }
			stat := os.stat(full) or {
				skipped++
				continue
			}
			is_dir := os.is_dir(full)
			entry := IndexEntry {
				path: full
				name: name
				is_dir: is_dir
				size_bytes: if is_dir { u64(0) } else { u64(stat.size) }
				modified_unix: stat.mtime
				ext: if is_dir { '' } else { os.file_ext(name).trim_left('.') }
			}
			line := json2.encode(entry)
			out.writeln(line) or {
				failed = err.msg()
				break
			}
			count++
			if count % 256 == 0 {
				emit_event(id, 'index', 'running', count, 0, 0)
			}
			if is_dir {
				canonical := os.real_path(full).to_lower()
				if canonical !in visited_dirs {
					visited_dirs[canonical] = true
					pending << full
				}
			}
		}
		if failed.len > 0 { break }
	}
	out.close()
	if failed.len > 0 {
		os.rm(temp_path) or {}
		emit_event(id, 'index', 'failed', count, 0, 0)
		emit_err(id, 'io_error', failed)
		return
	}
	os.mv(temp_path, index_path) or {
		// On Windows, replacing an existing file can fail if the target already exists.
		// Only replace once the temporary snapshot is fully written and closed.
		if os.exists(index_path) {
			backup_path := '${index_abs}.bak-${id}'
			os.rm(backup_path) or {}
			os.mv(index_path, backup_path) or {
				os.rm(temp_path) or {}
				emit_event(id, 'index', 'failed', count, 0, 0)
				emit_err(id, 'io_error', err.msg())
				return
			}
			os.mv(temp_path, index_path) or {
				os.mv(backup_path, index_path) or {}
				os.rm(temp_path) or {}
				emit_event(id, 'index', 'failed', count, 0, 0)
				emit_err(id, 'io_error', err.msg())
				return
			}
			os.rm(backup_path) or {}
		} else {
			os.rm(temp_path) or {}
			emit_event(id, 'index', 'failed', count, 0, 0)
			emit_err(id, 'io_error', err.msg())
			return
		}
	}
	emit_event(id, 'index', 'completed', count, count, 0)
	emit('{"v":${proto_version},"id":${id},"type":"indexed","root":"${json_esc(root)}","index":"${json_esc(index_path)}","count":${count},"skipped":${skipped}}')
}

fn stream_index_entries(index_path string, on_entry fn (IndexEntry)) ! {
	mut file := os.open(index_path)!
	defer { file.close() }
	mut chunk := []u8{len: copy_chunk_bytes}
	mut carry := []u8{}
	for {
		n := file.read(mut chunk) or { break }
		if n <= 0 { break }
		mut start := 0
		for i := 0; i < n; i++ {
			if chunk[i] == `\n` {
				mut line := ''
				if carry.len > 0 {
					carry << chunk[start..i]
					line = carry.bytestr().trim_right('\r')
					carry.clear()
				} else {
					line = chunk[start..i].bytestr().trim_right('\r')
				}
				start = i + 1
				if line.len > 0 {
					entry := json2.decode[IndexEntry](line) or { continue }
					on_entry(entry)
				}
			}
		}
		if start < n {
			carry << chunk[start..n]
		}
	}
	if carry.len > 0 {
		line := carry.bytestr().trim_right('\r')
		if line.len > 0 {
			entry := json2.decode[IndexEntry](line) or { return }
			on_entry(entry)
		}
	}
}

fn handle_search(id u64, index_path string, query string) {
	mut matched := u64(0)
	stream_index_entries(index_path, fn [id, query, mut matched] (entry IndexEntry) {
		if !matches_index_query(entry, query) { return }
		matched++
		emit('{"v":${proto_version},"id":${id},"type":"search_item","item":${json2.encode(entry)}}')
	}) or {
		emit_err(id, 'index_not_found', err.msg())
		return
	}
	emit('{"v":${proto_version},"id":${id},"type":"search_complete","query":"${json_esc(query)}","count":${matched}}')
}

fn hash_file(path string) ?string {
	mut file := os.open(path) or { return none }
	defer { file.close() }
	mut digest := sha256.new()
	mut buf := []u8{len: copy_chunk_bytes}
	total := u64(os.file_size(path))
	mut done := u64(0)
	for {
		n := file.read(mut buf) or {
			if done >= total { break }
			return none
		}
		if n <= 0 { break }
		digest.write(buf[..n]) or { return none }
		done += u64(n)
	}
	return digest.sum([]).hex()
}

fn handle_duplicates(id u64, index_path string) {
	mut by_size := map[u64][]IndexEntry{}
	stream_index_entries(index_path, fn [mut by_size] (entry IndexEntry) {
		if entry.is_dir { return }
		mut group := by_size[entry.size_bytes]
		group << entry
		by_size[entry.size_bytes] = group
	}) or {
		emit_err(id, 'index_not_found', err.msg())
		return
	}
	mut group_id := u64(0)
	mut skipped := u64(0)
	for _, candidates in by_size {
		if candidates.len < 2 { continue }
		mut by_hash := map[string][]IndexEntry{}
		for entry in candidates {
			hash := hash_file(entry.path) or {
				skipped++
				continue
			}
			mut group := by_hash[hash]
			group << entry
			by_hash[hash] = group
		}
		for hash, group in by_hash {
			if group.len < 2 { continue }
			group_id++
			emit('{"v":${proto_version},"id":${id},"type":"duplicate_group","group_id":${group_id},"size_bytes":${group[0].size_bytes},"sha256":"${hash}","items":[${group.map(json2.encode(it)).join(",")}] }')
		}
	}
	emit('{"v":${proto_version},"id":${id},"type":"duplicates_complete","groups":${group_id},"skipped":${skipped}}')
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
		if os.exists(dst) {
			emit_event(id, kind, 'failed', 0, 0, 0)
			emit_err(id, 'already_exists', 'destination already exists: ${dst}')
			return false
		}
		emit_event(id, kind, 'preparing', 0, 0, 0)
		os.cp_all(src, dst, false) or {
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
	if req.v != proto_version {
		emit_err(req.id, 'protocol_version', 'expected v: ${proto_version}')
		return true
	}
	match req.cmd {
		'ping' { emit_ok(req.id, 'pong v${proto_version}') }
		'drives' { handle_drives(req.id) }
		'list' { handle_list(req.id, req.path) }
		'index' { handle_index(req.id, req.path, req.dst) }
		'search' { handle_search(req.id, req.path, req.query) }
		'duplicates' { handle_duplicates(req.id, req.path) }
		'archive_list' { handle_archive_list(req.id, req.path) }
		'archive_extract' { handle_archive_extract(req.id, req.path, req.dst) }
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
			'--index' {
				if args.len > 2 { handle_index(1, args[1], args[2]) } else { emit_err(1, 'bad_arg', 'missing root/index path') }
				return
			}
			'--search' {
				if args.len > 2 { handle_search(1, args[1], args[2]) } else { emit_err(1, 'bad_arg', 'missing index/query') }
				return
			}
			'--duplicates' {
				if args.len > 1 { handle_duplicates(1, args[1]) } else { emit_err(1, 'bad_arg', 'missing index path') }
				return
			}
			'--archive-list' {
				if args.len > 1 { handle_archive_list(1, args[1]) } else { emit_err(1, 'bad_arg', 'missing archive path') }
				return
			}
			'--archive-extract' {
				if args.len > 2 { handle_archive_extract(1, args[1], args[2]) } else { emit_err(1, 'bad_arg', 'missing archive/destination path') }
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
