module main

import os
import time

fn test_json_esc_escapes_protocol_strings() {
	assert json_esc('quote " slash \\ newline\nreturn\r tab\t') == 'quote \\" slash \\\\ newline\\nreturn\\r tab\\t'
}

fn test_modified_time_handles_unknown_timestamp() {
	assert format_modified(0) == 'Unknown'
}

fn test_index_query_supports_compound_name_type_extension_and_size_filters() {
	entry := IndexEntry{
		path: 'C:\\Archive\\manual.txt'
		name: 'manual.txt'
		ext: 'txt'
		size_bytes: 2048
	}
	assert matches_index_query(entry, 'manual type:document ext:txt size>=2kb')
	assert !matches_index_query(entry, 'type:archive')
	assert !matches_index_query(entry, 'size>3kb')
}

fn test_streamed_sha256_hashes_identical_files_equally() {
	base := os.join_path(os.temp_dir(), 'lilith-index-hash-${time.now().unix_milli()}')
	left := '${base}-left.txt'
	right := '${base}-right.txt'
	defer {
		os.rm(left) or {}
		os.rm(right) or {}
	}
	os.write_file(left, 'same indexed content') or { panic(err) }
	os.write_file(right, 'same indexed content') or { panic(err) }
	left_hash := hash_file(left) or { panic('left hash failed') }
	right_hash := hash_file(right) or { panic('right hash failed') }
	assert left_hash == right_hash
}

fn test_archive_preflight_rejects_absolute_and_parent_traversal_paths() {
	assert archive_paths_safe('folder/file.txt')
	assert !archive_paths_safe('../outside.txt')
	assert !archive_paths_safe('C:/outside.txt')
	assert !archive_paths_safe('/outside.txt')
	assert !archive_paths_safe('folder/sub:ads_stream')
	assert !archive_paths_safe('\\\\?\\C:\\outside.txt')
	assert !archive_paths_safe('folder\\..\\escape.txt')
}

fn test_archive_verbose_rejects_links_and_special_entries() {
	assert archive_verbose_safe('-rw-r--r-- 0 0 0 10 Jan 1 12:00 nested/file.txt\ndrwxr-xr-x 0 0 0 0 Jan 1 12:00 nested/')
	assert !archive_verbose_safe('lrwxrwxrwx 0 0 0 0 Jan 1 12:00 link -> /etc/passwd')
	assert !archive_verbose_safe('-rw-r--r-- 0 0 0 0 Jan 1 12:00 hard link to other.txt')
	assert !archive_verbose_safe('crw-r--r-- 0 0 0 0 Jan 1 12:00 devnode')
}

fn test_json_esc_escapes_control_characters() {
	assert json_esc('a\x08b\x0cc\x01d') == 'a\\bb\\fc\\u0001d'
}
