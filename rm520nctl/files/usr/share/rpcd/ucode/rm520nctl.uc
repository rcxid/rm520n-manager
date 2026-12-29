'use strict';

import { popen } from 'fs';
import { cursor } from 'uci';

const BIN = '/usr/bin/rm520nctl';

let ucode_socket = null;
try {
	ucode_socket = require('socket');
} catch (e) {
	ucode_socket = null;
}

function get_socket_path() {
	let c = cursor();
	return c.get('rm520nctl', 'main', 'socket') || '/run/rm520nctl.sock';
}

function call_daemon_socket(sock_path, payload) {
	if (!ucode_socket)
		return null;

	let s = ucode_socket.connect(sock_path, { family: ucode_socket.AF_UNIX });
	if (!s)
		return null;

	s.send(payload + '\n');
	let buf = '';
	while (true) {
		let chunk = s.recv(4096);
		if (!chunk || length(chunk) == 0)
			break;
		buf += chunk;
		if (index(buf, '\n') >= 0)
			break;
	}
	s.close();

	if (length(buf) == 0)
		return null;

	try {
		return json(buf);
	} catch (e) {
		return null;
	}
}

function call_daemon_cli(sock_path, method, params) {
	let pjson = sprintf('%J', params || {});
	let escaped_method = replace(method, /'/g, "'\\''");
	let escaped_params = replace(pjson, /'/g, "'\\''");
	let escaped_sock = replace(sock_path, /'/g, "'\\''");
	let cmd = sprintf("%s rpc '%s' --params '%s' --socket '%s'", BIN, escaped_method, escaped_params, escaped_sock);

	let p = popen(cmd, 'r');
	if (!p)
		return { ok: false, error: { code: 'EXEC_ERROR', message: 'failed to execute rm520nctl' } };

	let out = p.read('all');
	p.close();

	try {
		return json(out);
	} catch (e) {
		return { ok: false, error: { code: 'INVALID_JSON', message: 'invalid response from rm520nctl' } };
	}
}

function rpc_call(method, params) {
	let sock_path = get_socket_path();
	let req = { id: 1, method: method, params: params || {} };

	let res = call_daemon_socket(sock_path, sprintf('%J', req));
	if (res != null)
		return res;

	return call_daemon_cli(sock_path, method, params);
}

const methods = {
	status: {
		call: () => rpc_call('status', {})
	},
	refresh: {
		call: () => rpc_call('refresh', {})
	},
	neighbors: {
		call: () => rpc_call('neighbors', {})
	},
	get_band_config: {
		call: () => rpc_call('get_band_config', {})
	},
	set_mode: {
		args: { mode: '' },
		call: (req) => rpc_call('set_mode', { mode: req.args.mode })
	},
	set_nr5g_mode: {
		args: { mode: 0 },
		call: (req) => rpc_call('set_nr5g_mode', { mode: req.args.mode })
	},
	set_bands: {
		args: { key: '', bands: [] },
		call: (req) => rpc_call('set_bands', { key: req.args.key, bands: req.args.bands })
	},
	reset_bands: {
		args: { key: '' },
		call: (req) => rpc_call('reset_bands', { key: req.args.key })
	},
	lock_cell: {
		args: { rat: '', pci: 0, arfcn: 0, earfcn: 0, scs: 0, band: 0 },
		call: (req) => rpc_call('lock_cell', req.args)
	},
	confirm_lock: {
		call: () => rpc_call('confirm_lock', {})
	},
	unlock_cell: {
		args: { rat: 'all' },
		call: (req) => rpc_call('unlock_cell', { rat: req.args.rat || 'all' })
	},
	reboot_modem: {
		call: () => rpc_call('reboot_modem', {})
	},
	set_qmap: {
		args: { enabled: true },
		call: (req) => rpc_call('set_qmap', { enabled: req.args.enabled })
	},
	sms_list: {
		call: () => rpc_call('sms_list', {})
	},
	sms_send: {
		args: { to: '', text: '' },
		call: (req) => rpc_call('sms_send', { to: req.args.to, text: req.args.text })
	},
	sms_delete: {
		args: { index: 0 },
		call: (req) => rpc_call('sms_delete', { index: req.args.index })
	},
	at: {
		args: { cmd: '', timeout_ms: 2000 },
		call: (req) => rpc_call('at', { cmd: req.args.cmd, timeout_ms: req.args.timeout_ms || 2000 })
	}
};

return { rm520nctl: methods };
