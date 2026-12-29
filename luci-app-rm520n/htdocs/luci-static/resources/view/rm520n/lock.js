'use strict';
'require view';
'require rpc';
'require ui';

const callGetBands = rpc.declare({
	object: 'rm520nctl',
	method: 'get_band_config',
	expect: {}
});

const callSetMode = rpc.declare({
	object: 'rm520nctl',
	method: 'set_mode',
	params: ['mode'],
	expect: {}
});

const callSetNr5gMode = rpc.declare({
	object: 'rm520nctl',
	method: 'set_nr5g_mode',
	params: ['mode'],
	expect: {}
});

const callSetBands = rpc.declare({
	object: 'rm520nctl',
	method: 'set_bands',
	params: ['key', 'bands'],
	expect: {}
});

const callResetBands = rpc.declare({
	object: 'rm520nctl',
	method: 'reset_bands',
	params: ['key'],
	expect: {}
});

const callLockCell = rpc.declare({
	object: 'rm520nctl',
	method: 'lock_cell',
	params: ['rat', 'pci', 'arfcn', 'earfcn', 'scs', 'band'],
	expect: {}
});

const callConfirmLock = rpc.declare({
	object: 'rm520nctl',
	method: 'confirm_lock',
	expect: {}
});

const callUnlockCell = rpc.declare({
	object: 'rm520nctl',
	method: 'unlock_cell',
	params: ['rat'],
	expect: {}
});

const callNeighbors = rpc.declare({
	object: 'rm520nctl',
	method: 'neighbors',
	expect: {}
});

function parseBands(text) {
	return String(text || '')
		.split(/[\s,:;]+/)
		.map(function (s) { return parseInt(s, 10); })
		.filter(function (n) { return !isNaN(n) && n > 0; });
}

function showResult(res, okMsg) {
	if (res && res.ok) {
		ui.addNotification(null, E('p', {}, okMsg), 'info');
	} else {
		const msg = (res && res.error && res.error.message) ? res.error.message : _('Operation failed.');
		ui.addNotification(null, E('p', {}, msg), 'danger');
	}
}

return view.extend({
	load: function () {
		return callGetBands();
	},

	render: function (bandRes) {
		const data = (bandRes && bandRes.ok && bandRes.data) ? bandRes.data : {};

		const modeSelect = E('select', { 'class': 'cbi-input-select' }, [
			E('option', { 'value': 'AUTO', 'selected': data.mode_pref === 'AUTO' ? '' : null }, 'AUTO'),
			E('option', { 'value': 'NR5G', 'selected': data.mode_pref === 'NR5G' ? '' : null }, 'NR5G (5G Only)'),
			E('option', { 'value': 'LTE', 'selected': data.mode_pref === 'LTE' ? '' : null }, 'LTE (4G Only)'),
			E('option', { 'value': 'LTE:NR5G', 'selected': data.mode_pref === 'LTE:NR5G' ? '' : null }, 'LTE:NR5G')
		]);

		const nr5gModeSelect = E('select', { 'class': 'cbi-input-select' }, [
			E('option', { 'value': '0', 'selected': data.nr5g_disable_mode === 0 ? '' : null }, _('SA + NSA Auto')),
			E('option', { 'value': '2', 'selected': data.nr5g_disable_mode === 2 ? '' : null }, _('SA Only')),
			E('option', { 'value': '1', 'selected': data.nr5g_disable_mode === 1 ? '' : null }, _('NSA Only'))
		]);

		const lteInput = E('input', {
			'class': 'cbi-input-text',
			'style': 'width:100%',
			'value': (data.lte_bands || []).join(':')
		});
		const saInput = E('input', {
			'class': 'cbi-input-text',
			'style': 'width:100%',
			'value': (data.nr5g_sa_bands || []).join(':')
		});
		const nsaInput = E('input', {
			'class': 'cbi-input-text',
			'style': 'width:100%',
			'value': (data.nr5g_nsa_bands || []).join(':')
		});

		const ratSelect = E('select', { 'class': 'cbi-input-select' }, [
			E('option', { 'value': '5g' }, '5G (NR-SA)'),
			E('option', { 'value': '4g' }, '4G (LTE)')
		]);
		const pciInput = E('input', { 'class': 'cbi-input-text', 'placeholder': '822' });
		const arfcnInput = E('input', { 'class': 'cbi-input-text', 'placeholder': '504990' });
		const scsInput = E('input', { 'class': 'cbi-input-text', 'value': '30', 'placeholder': '15 / 30' });
		const bandInput = E('input', { 'class': 'cbi-input-text', 'placeholder': '41' });

		const neighborBox = E('div', { 'style': 'margin-top:8px' }, E('em', {}, _('Click "Scan Neighbors" to load nearby cells.')));

		return E('div', { 'class': 'cbi-map' }, [
			E('h2', {}, _('Band & Cell Lock')),
			E('div', { 'class': 'cbi-map-descr' }, _('Cell lock activates an automatic rollback timer. Remember to click "Confirm Lock" once connectivity is verified.')),

			E('div', { 'class': 'cbi-section' }, [
				E('h3', {}, _('Network Mode Preference')),
				E('div', { 'style': 'display:flex;gap:8px;align-items:center;flex-wrap:wrap' }, [
					modeSelect,
					E('button', {
						'class': 'btn cbi-button-apply',
						'click': function () {
							callSetMode(modeSelect.value).then(function (r) {
								showResult(r, _('Mode preference updated to %s.').format(modeSelect.value));
							});
						}
					}, _('Apply Mode')),
					nr5gModeSelect,
					E('button', {
						'class': 'btn cbi-button-apply',
						'click': function () {
							const m = parseInt(nr5gModeSelect.value, 10);
							callSetNr5gMode(m).then(function (r) {
								showResult(r, _('NR5G SA/NSA mode updated.'));
							});
						}
					}, _('Apply SA/NSA'))
				])
			]),

			E('div', { 'class': 'cbi-section' }, [
				E('h3', {}, _('Band Lock (colon-separated numbers)')),
				E('table', { 'class': 'table' }, [
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'width:20%;font-weight:600' }, _('LTE Bands')),
						E('td', { 'class': 'td left' }, lteInput),
						E('td', { 'class': 'td right', 'style': 'width:22%;white-space:nowrap' }, [
							E('button', {
								'class': 'btn cbi-button-apply',
								'style': 'margin-right:6px',
								'click': function () {
									const bands = parseBands(lteInput.value);
									callSetBands('lte_band', bands).then(function (r) {
										showResult(r, _('LTE bands updated.'));
									});
								}
							}, _('Apply')),
							E('button', {
								'class': 'btn cbi-button-reset',
								'click': function () {
									callResetBands('lte_band').then(function (r) {
										if (r && r.ok && r.data && r.data.bands)
											lteInput.value = r.data.bands;
										showResult(r, _('LTE bands restored to default.'));
									});
								}
							}, _('Reset Default'))
						])
					]),
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'width:20%;font-weight:600' }, _('NR5G SA Bands')),
						E('td', { 'class': 'td left' }, saInput),
						E('td', { 'class': 'td right', 'style': 'width:22%;white-space:nowrap' }, [
							E('button', {
								'class': 'btn cbi-button-apply',
								'style': 'margin-right:6px',
								'click': function () {
									const bands = parseBands(saInput.value);
									callSetBands('nr5g_band', bands).then(function (r) {
										showResult(r, _('NR5G SA bands updated.'));
									});
								}
							}, _('Apply')),
							E('button', {
								'class': 'btn cbi-button-reset',
								'click': function () {
									callResetBands('nr5g_band').then(function (r) {
										if (r && r.ok && r.data && r.data.bands)
											saInput.value = r.data.bands;
										showResult(r, _('NR5G SA bands restored to default.'));
									});
								}
							}, _('Reset Default'))
						])
					]),
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'width:20%;font-weight:600' }, _('NR5G NSA Bands')),
						E('td', { 'class': 'td left' }, nsaInput),
						E('td', { 'class': 'td right', 'style': 'width:22%;white-space:nowrap' }, [
							E('button', {
								'class': 'btn cbi-button-apply',
								'style': 'margin-right:6px',
								'click': function () {
									const bands = parseBands(nsaInput.value);
									callSetBands('nsa_nr5g_band', bands).then(function (r) {
										showResult(r, _('NR5G NSA bands updated.'));
									});
								}
							}, _('Apply')),
							E('button', {
								'class': 'btn cbi-button-reset',
								'click': function () {
									callResetBands('nsa_nr5g_band').then(function (r) {
										if (r && r.ok && r.data && r.data.bands)
											nsaInput.value = r.data.bands;
										showResult(r, _('NR5G NSA bands restored to default.'));
									});
								}
							}, _('Reset Default'))
						])
					])
				])
			]),

			E('div', { 'class': 'cbi-section' }, [
				E('h3', {}, _('Cell Lock')),
				E('table', { 'class': 'table' }, [
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'width:20%;font-weight:600' }, _('RAT')),
						E('td', { 'class': 'td left' }, ratSelect)
					]),
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'font-weight:600' }, _('PCI')),
						E('td', { 'class': 'td left' }, pciInput)
					]),
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'font-weight:600' }, _('ARFCN / EARFCN')),
						E('td', { 'class': 'td left' }, arfcnInput)
					]),
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'font-weight:600' }, _('SCS (5G only, kHz)')),
						E('td', { 'class': 'td left' }, scsInput)
					]),
					E('tr', { 'class': 'tr' }, [
						E('td', { 'class': 'td left', 'style': 'font-weight:600' }, _('Band (5G only)')),
						E('td', { 'class': 'td left' }, bandInput)
					])
				]),
				E('div', { 'style': 'margin-top:8px;display:flex;gap:8px;flex-wrap:wrap' }, [
					E('button', {
						'class': 'btn cbi-button-apply',
						'click': function () {
							const rat = ratSelect.value;
							const pci = parseInt(pciInput.value, 10) || 0;
							const arfcn = parseInt(arfcnInput.value, 10) || 0;
							const scs = parseInt(scsInput.value, 10) || 0;
							const band = parseInt(bandInput.value, 10) || 0;
							callLockCell(rat, pci, arfcn, arfcn, scs, band).then(function (r) {
								showResult(r, _('Cell lock applied. Guard timer started — confirm lock once stable.'));
							});
						}
					}, _('Lock Cell')),
					E('button', {
						'class': 'btn cbi-button-save',
						'click': function () {
							callConfirmLock().then(function (r) {
								showResult(r, _('Cell lock confirmed; auto-rollback cancelled.'));
							});
						}
					}, _('Confirm Lock')),
					E('button', {
						'class': 'btn cbi-button-reset',
						'click': function () {
							callUnlockCell('all').then(function (r) {
								showResult(r, _('All cell locks cleared.'));
							});
						}
					}, _('Unlock All'))
				])
			]),

			E('div', { 'class': 'cbi-section' }, [
				E('h3', {}, _('Neighbor Cell Scan')),
				E('button', {
					'class': 'btn cbi-button-action',
					'click': function (ev) {
						ev.target.disabled = true;
						callNeighbors().then(function (r) {
							while (neighborBox.firstChild) neighborBox.removeChild(neighborBox.firstChild);
							if (!r || !r.ok) {
								neighborBox.appendChild(E('div', { 'class': 'alert-message warning' }, (r && r.error && r.error.message) || _('Scan failed.')));
								return;
							}
							const list = r.data || [];
							if (!list.length) {
								neighborBox.appendChild(E('em', {}, _('No neighbor cells reported.')));
								return;
							}
							const tbl = E('table', { 'class': 'table' }, [
								E('tr', { 'class': 'tr table-titles' }, [
									E('th', { 'class': 'th' }, _('RAT')),
									E('th', { 'class': 'th' }, _('ARFCN')),
									E('th', { 'class': 'th' }, _('PCI')),
									E('th', { 'class': 'th' }, _('RSRP')),
									E('th', { 'class': 'th' }, _('RSRQ')),
									E('th', { 'class': 'th' }, _('SINR')),
									E('th', { 'class': 'th' }, '')
								])
							]);
							list.forEach(function (c) {
								tbl.appendChild(E('tr', { 'class': 'tr' }, [
									E('td', { 'class': 'td' }, c.rat || '-'),
									E('td', { 'class': 'td' }, c.arfcn != null ? String(c.arfcn) : '-'),
									E('td', { 'class': 'td' }, c.pci != null ? String(c.pci) : '-'),
									E('td', { 'class': 'td' }, c.rsrp != null ? c.rsrp + ' dBm' : '-'),
									E('td', { 'class': 'td' }, c.rsrq != null ? c.rsrq + ' dB' : '-'),
									E('td', { 'class': 'td' }, c.sinr != null ? c.sinr + ' dB' : '-'),
									E('td', { 'class': 'td right' }, E('button', {
										'class': 'btn cbi-button-action',
										'click': function () {
											ratSelect.value = (c.rat && c.rat.indexOf('NR5G') === 0) ? '5g' : '4g';
											pciInput.value = c.pci != null ? String(c.pci) : '';
											arfcnInput.value = c.arfcn != null ? String(c.arfcn) : '';
										}
									}, _('Use')))
								]));
							});
							neighborBox.appendChild(tbl);
						}).finally(function () {
							ev.target.disabled = false;
						});
					}
				}, _('Scan Neighbors')),
				neighborBox
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
