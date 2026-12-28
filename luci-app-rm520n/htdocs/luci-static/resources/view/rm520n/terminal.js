'use strict';
'require view';
'require rpc';

const callAt = rpc.declare({
	object: 'rm520nctl',
	method: 'at',
	params: ['cmd', 'timeout_ms'],
	expect: {}
});

const PRESETS = [
	'ATI',
	'AT+QGMR',
	'AT+CPIN?',
	'AT+QENG="servingcell"',
	'AT+QCAINFO',
	'AT+QTEMP',
	'AT+QCFG="data_interface"',
	'AT+QCFG="usbnet"'
];

return view.extend({
	render: function () {
		const cmdInput = E('input', {
			'class': 'cbi-input-text',
			'style': 'flex:1;font-family:monospace',
			'placeholder': 'AT+QTEMP'
		});
		const output = E('pre', {
			'style': 'background:#1e1e1e;color:#e6e6e6;padding:12px;border-radius:4px;min-height:260px;max-height:460px;overflow:auto;font-family:monospace;white-space:pre-wrap'
		}, '');

		function send(cmd) {
			const trimmed = String(cmd || '').trim();
			if (!trimmed) return;
			cmdInput.value = trimmed;
			output.textContent += '>> ' + trimmed + '\n';
			output.scrollTop = output.scrollHeight;

			callAt(trimmed, 3000).then(function (r) {
				if (r && r.ok) {
					const body = (r.data && r.data.response) ? r.data.response : '(OK)';
					output.textContent += body + '\n\n';
				} else {
					const err = (r && r.error) ? (r.error.code + ': ' + r.error.message) : 'unknown error';
					output.textContent += '[ERROR] ' + err + '\n\n';
				}
				output.scrollTop = output.scrollHeight;
			});
		}

		cmdInput.addEventListener('keydown', function (ev) {
			if (ev.key === 'Enter') {
				ev.preventDefault();
				send(cmdInput.value);
			}
		});

		const presetBar = E('div', { 'style': 'display:flex;gap:6px;flex-wrap:wrap;margin-bottom:10px' });
		PRESETS.forEach(function (cmd) {
			presetBar.appendChild(E('button', {
				'class': 'btn',
				'style': 'font-family:monospace',
				'click': function () { send(cmd); }
			}, cmd));
		});

		return E('div', { 'class': 'cbi-map' }, [
			E('h2', {}, _('AT Terminal')),
			E('div', { 'class': 'cbi-map-descr' }, _('Send raw AT commands through the rm520nctl daemon serial queue (safe alongside polling).')),
			E('div', { 'class': 'cbi-section' }, [
				presetBar,
				E('div', { 'style': 'display:flex;gap:8px;margin-bottom:10px' }, [
					cmdInput,
					E('button', {
						'class': 'btn cbi-button-apply',
						'click': function () { send(cmdInput.value); }
					}, _('Send')),
					E('button', {
						'class': 'btn cbi-button-reset',
						'click': function () { output.textContent = ''; }
					}, _('Clear'))
				]),
				output
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
