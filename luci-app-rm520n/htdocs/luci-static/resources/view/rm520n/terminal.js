'use strict';
'require view';
'require rpc';

const callAt = rpc.declare({
	object: 'rm520nctl',
	method: 'at',
	params: ['cmd', 'timeout_ms'],
	expect: {}
});

return view.extend({
	render: function () {
		const presets = [
			{ cmd: 'ATI', desc: _('Modem manufacturer, model, and firmware revision') },
			{ cmd: 'AT+QGMR', desc: _('Full modem firmware build version') },
			{ cmd: 'AT+CPIN?', desc: _('Check SIM card status') },
			{ cmd: 'AT+CNUM', desc: _('Read SIM subscriber phone number') },
			{ cmd: 'AT+COPS?', desc: _('Query current operator and access technology') },
			{ cmd: 'AT+QENG="servingcell"', desc: _('Query serving cell and signal metrics') },
			{ cmd: 'AT+QENG="neighbourcell"', desc: _('Scan nearby 4G/5G neighbor cells') },
			{ cmd: 'AT+QCAINFO', desc: _('Query carrier aggregation (PCC/SCC) info') },
			{ cmd: 'AT+QTEMP', desc: _('Read modem temperature sensors') },
			{ cmd: 'AT+QNWPREFCFG="mode_pref"', desc: _('Query network mode preference (AUTO/LTE/NR5G)') },
			{ cmd: 'AT+QNWPREFCFG="nr5g_disable_mode"', desc: _('Query NR5G SA/NSA mode (0=auto, 1=NSA, 2=SA)') },
			{ cmd: 'AT+QCFG="data_interface"', desc: _('Query data interface (0=USB, 1=PCIe)') },
			{ cmd: 'AT+QCFG="pcie/mode"', desc: _('Query PCIe mode (1=RC mode)') },
			{ cmd: 'AT+QCFG="usbnet"', desc: _('Query USB network mode (0=QMI, 2=MBIM)') }
		];

		const presetSelect = E('select', {
			'class': 'cbi-input-select',
			'style': 'flex:1'
		}, [
			E('option', { 'value': '' }, _('-- Select a preset AT command --'))
		]);
		presets.forEach(function (p) {
			presetSelect.appendChild(E('option', { 'value': p.cmd }, p.cmd + ' — ' + p.desc));
		});

		const presetHint = E('div', {
			'style': 'font-size:0.9em;color:#666;margin:4px 0 10px 0;min-height:1.2em'
		}, '');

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

		presetSelect.addEventListener('change', function () {
			const selected = presetSelect.value;
			if (!selected) {
				presetHint.textContent = '';
				return;
			}
			cmdInput.value = selected;
			const item = presets.find(function (p) { return p.cmd === selected; });
			presetHint.textContent = item ? item.desc : '';
			cmdInput.focus();
		});

		cmdInput.addEventListener('keydown', function (ev) {
			if (ev.key === 'Enter') {
				ev.preventDefault();
				send(cmdInput.value);
			}
		});

		return E('div', { 'class': 'cbi-map' }, [
			E('h2', {}, _('AT Terminal')),
			E('div', { 'class': 'cbi-map-descr' }, _('Send raw AT commands through the rm520nctl daemon serial queue (safe alongside polling).')),
			E('div', { 'class': 'cbi-section' }, [
				E('div', { 'style': 'display:flex;gap:8px;align-items:center' }, [
					E('label', { 'style': 'font-weight:600;white-space:nowrap' }, _('Preset Command')),
					presetSelect
				]),
				presetHint,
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
