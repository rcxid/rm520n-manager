'use strict';
'require view';
'require rpc';
'require poll';
'require ui';

const callStatus = rpc.declare({
	object: 'rm520nctl',
	method: 'status',
	expect: {}
});

const callRefresh = rpc.declare({
	object: 'rm520nctl',
	method: 'refresh',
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

const callSetQmap = rpc.declare({
	object: 'rm520nctl',
	method: 'set_qmap',
	params: ['enabled'],
	expect: {}
});

function fmt(val, suffix) {
	if (val === null || val === undefined || val === '')
		return '-';
	return suffix ? String(val) + suffix : String(val);
}

function kvTable(rows) {
	const tbl = E('table', { 'class': 'table' });
	rows.forEach(function (pair) {
		tbl.appendChild(E('tr', { 'class': 'tr' }, [
			E('td', { 'class': 'td left', 'style': 'width:32%;font-weight:600' }, pair[0]),
			E('td', { 'class': 'td left' }, pair[1])
		]));
	});
	return tbl;
}

function formatDataInterface(val) {
	if (val === 1) return '1 (PCIe / eth1)';
	if (val === 0) return '0 (USB / wwan0)';
	return fmt(val);
}

function formatUsbnet(val) {
	const map = { 0: '0 (QMI)', 1: '1 (ECM)', 2: '2 (MBIM)', 3: '3 (RNDIS)' };
	return (val !== null && val !== undefined && map[val]) ? map[val] : fmt(val);
}

function formatOperatorName(name) {
	if (!name) return '-';
	const map = {
		'CHINA MOBILE': _('China Mobile'),
		'CHN-CT': _('China Telecom'),
		'CHN-UNICOM': _('China Unicom'),
		'CHN-CBN': _('China Broadnet')
	};
	return map[name] || name;
}

function renderServingCell(cell) {
	if (!cell)
		return E('em', {}, _('No serving cell data.'));

	if (cell.rat === 'nr5g_sa') {
		return kvTable([
			[_('RAT'), 'NR5G-SA (' + fmt(cell.duplex) + ')'],
			[_('State'), fmt(cell.state)],
			[_('PLMN'), fmt(cell.mcc) + '-' + fmt(cell.mnc)],
			[_('Band / BW'), 'n' + fmt(cell.band) + ' / ' + fmt(cell.bandwidth)],
			[_('ARFCN / PCI'), fmt(cell.arfcn) + ' / ' + fmt(cell.pci)],
			[_('Cell ID / TAC'), fmt(cell.cell_id) + ' / ' + fmt(cell.tac)],
			[_('RSRP / RSRQ / SINR'), fmt(cell.rsrp, ' dBm') + ' / ' + fmt(cell.rsrq, ' dB') + ' / ' + fmt(cell.sinr, ' dB')]
		]);
	}

	if (cell.rat === 'nr5g_nsa') {
		return kvTable([
			[_('RAT'), 'NR5G-NSA'],
			[_('LTE Anchor Band / PCI / EARFCN'), 'B' + fmt(cell.lte_band) + ' / ' + fmt(cell.lte_pci) + ' / ' + fmt(cell.lte_earfcn)],
			[_('LTE RSRP / RSRQ / SINR'), fmt(cell.lte_rsrp, ' dBm') + ' / ' + fmt(cell.lte_rsrq, ' dB') + ' / ' + fmt(cell.lte_sinr, ' dB')],
			[_('NR Band / PCI / ARFCN'), 'n' + fmt(cell.nr_band) + ' / ' + fmt(cell.nr_pci) + ' / ' + fmt(cell.nr_arfcn)],
			[_('NR RSRP / RSRQ / SINR'), fmt(cell.nr_rsrp, ' dBm') + ' / ' + fmt(cell.nr_rsrq, ' dB') + ' / ' + fmt(cell.nr_sinr, ' dB')]
		]);
	}

	if (cell.rat === 'lte') {
		return kvTable([
			[_('RAT'), 'LTE (' + fmt(cell.duplex) + ')'],
			[_('State'), fmt(cell.state)],
			[_('PLMN'), fmt(cell.mcc) + '-' + fmt(cell.mnc)],
			[_('Band / PCI / EARFCN'), 'B' + fmt(cell.band) + ' / ' + fmt(cell.pci) + ' / ' + fmt(cell.earfcn)],
			[_('Cell ID / TAC'), fmt(cell.cell_id) + ' / ' + fmt(cell.tac)],
			[_('RSRP / RSRQ / RSSI / SINR'), fmt(cell.rsrp, ' dBm') + ' / ' + fmt(cell.rsrq, ' dB') + ' / ' + fmt(cell.rssi, ' dBm') + ' / ' + fmt(cell.sinr, ' dB')]
		]);
	}

	return kvTable([
		[_('RAT'), _('Searching')],
		[_('State'), fmt(cell.state)]
	]);
}

function renderCa(carriers) {
	if (!carriers || !carriers.length)
		return E('em', {}, _('No carrier aggregation data.'));

	const tbl = E('table', { 'class': 'table' }, [
		E('tr', { 'class': 'tr table-titles' }, [
			E('th', { 'class': 'th' }, _('Role')),
			E('th', { 'class': 'th' }, _('Band')),
			E('th', { 'class': 'th' }, _('ARFCN')),
			E('th', { 'class': 'th' }, _('BW')),
			E('th', { 'class': 'th' }, _('PCI')),
			E('th', { 'class': 'th' }, _('RSRP / SINR'))
		])
	]);

	carriers.forEach(function (c) {
		tbl.appendChild(E('tr', { 'class': 'tr' }, [
			E('td', { 'class': 'td' }, fmt(c.role)),
			E('td', { 'class': 'td' }, fmt(c.band)),
			E('td', { 'class': 'td' }, fmt(c.arfcn)),
			E('td', { 'class': 'td' }, fmt(c.bandwidth)),
			E('td', { 'class': 'td' }, fmt(c.pci)),
			E('td', { 'class': 'td' }, fmt(c.rsrp, ' dBm') + ' / ' + fmt(c.sinr, ' dB'))
		]));
	});
	return tbl;
}

function renderTemps(temps) {
	if (!temps || !temps.length)
		return E('em', {}, _('No temperature readings.'));

	const tbl = E('table', { 'class': 'table' });
	for (let i = 0; i < temps.length; i += 2) {
		const a = temps[i];
		const b = temps[i + 1];
		tbl.appendChild(E('tr', { 'class': 'tr' }, [
			E('td', { 'class': 'td left', 'style': 'width:25%;font-weight:600' }, a.sensor),
			E('td', { 'class': 'td left', 'style': 'width:25%' }, fmt(a.celsius, ' °C')),
			E('td', { 'class': 'td left', 'style': 'width:25%;font-weight:600' }, b ? b.sensor : ''),
			E('td', { 'class': 'td left', 'style': 'width:25%' }, b ? fmt(b.celsius, ' °C') : '')
		]));
	}
	return tbl;
}

return view.extend({
	load: function () {
		return callStatus();
	},

	renderBody: function (container, res) {
		while (container.firstChild)
			container.removeChild(container.firstChild);

		if (!res || !res.ok || !res.data) {
			const msg = (res && res.error && res.error.message) ? res.error.message : _('Unable to reach rm520nctl daemon.');
			container.appendChild(E('div', { 'class': 'alert-message warning' }, msg));
			return;
		}

		const d = res.data;
		const guard = d.lock_guard || {};

		if (guard.active) {
			container.appendChild(E('div', { 'class': 'alert-message warning' }, [
				E('p', {}, _('Cell lock guard active for %s. Auto-unlock in %s s.').format(fmt(guard.target_rat), fmt(guard.remaining_secs))),
				E('div', { 'style': 'margin-top:8px;display:flex;gap:8px' }, [
					E('button', {
						'class': 'btn cbi-button-apply',
						'click': function () {
							callConfirmLock().then(function () { return callStatus(); }).then(function (r) {
								this.renderBody(container, r);
							}.bind(this));
						}.bind(this)
					}, _('Confirm Lock')),
					E('button', {
						'class': 'btn cbi-button-reset',
						'click': function () {
							callUnlockCell('all').then(function () { return callStatus(); }).then(function (r) {
								this.renderBody(container, r);
							}.bind(this));
						}.bind(this)
					}, _('Unlock Now'))
				])
			]));
		}

		const modem = d.modem || {};
		const op = d.operator || {};
		const qmap = d.qmap || {};
		const wd = d.watchdog || {};
		const simText = (typeof d.sim === 'string') ? d.sim : (d.sim ? JSON.stringify(d.sim) : '-');
		const updated = d.updated_at_unix ? new Date(d.updated_at_unix * 1000).toLocaleString() : '-';
		const qmapText = qmap.rule0_enabled
			? (_('Enabled') + ' (PDP ' + fmt(qmap.rule0_cid) + (qmap.wwan_connected ? ', ' + _('WWAN Connected') : ', ' + _('WWAN Disconnected')) + ')')
			: _('Disabled');
		const wdSummary = wd.enabled
			? (_('Enabled') + ' · ' + _('Failures') + ': ' + fmt(wd.consecutive_failures) + ' · ' + _('Reboots') + ': ' + fmt(wd.reboots_used) + (wd.last_action ? ' (' + wd.last_action + ')' : ''))
			: _('Disabled');

		if (d.connected && d.data_interface === 1 && !qmap.rule0_enabled) {
			container.appendChild(E('div', { 'class': 'alert-message warning' }, [
				E('p', {}, _('QMAP MPDN rule 0 is disabled. Enable auto-connect so the RM520N-GL routes 5G data to eth1.')),
				E('button', {
					'class': 'btn cbi-button-apply',
					'style': 'margin-top:8px',
					'click': function (ev) {
						ev.target.disabled = true;
						callSetQmap(true)
							.then(function () { return callRefresh(); })
							.then(function (r) { this.renderBody(container, r); }.bind(this))
							.catch(function (e) { ui.addNotification(null, E('p', {}, e.message), 'danger'); })
							.finally(function () { ev.target.disabled = false; });
					}.bind(this)
				}, _('Enable Auto-Connect'))
			]));
		}

		container.appendChild(E('div', { 'class': 'cbi-section' }, [
			E('h3', {}, _('Modem & SIM')),
			kvTable([
				[_('Daemon Connection'), d.connected ? _('Connected') : _('Disconnected') + (d.last_error ? ' (' + d.last_error + ')' : '')],
				[_('Manufacturer / Model'), fmt(modem.manufacturer) + ' ' + fmt(modem.model)],
				[_('Firmware'), fmt(modem.revision)],
				[_('IMEI'), fmt(modem.imei)],
				[_('SIM / IMSI / ICCID'), simText + ' / ' + fmt(modem.imsi) + ' / ' + fmt(modem.iccid)],
				[_('Phone Number'), fmt(modem.phone)],
				[_('Operator'), formatOperatorName(op.name) + (op.act !== null && op.act !== undefined ? ' (AcT ' + op.act + ')' : '')],
				[_('Data Interface'), formatDataInterface(d.data_interface)],
				[_('USB Mode'), formatUsbnet(d.usbnet)],
				[_('QMAP Auto-Connect'), qmapText],
				[_('WWAN IPv4 / IPv6'), fmt(qmap.wwan_ipv4) + ' / ' + fmt(qmap.wwan_ipv6)],
				[_('Watchdog'), wdSummary],
				[_('Last Updated'), updated]
			])
		]));

		container.appendChild(E('div', { 'class': 'cbi-section' }, [
			E('h3', {}, _('Serving Cell')),
			renderServingCell(d.serving_cell)
		]));

		container.appendChild(E('div', { 'class': 'cbi-section' }, [
			E('h3', {}, _('Carrier Aggregation')),
			renderCa(d.ca_carriers)
		]));

		container.appendChild(E('div', { 'class': 'cbi-section' }, [
			E('h3', {}, _('Temperatures')),
			renderTemps(d.temperatures)
		]));
	},

	render: function (initial) {
		const container = E('div', {});
		const self = this;

		this.renderBody(container, initial);

		const refreshBtn = E('button', {
			'class': 'btn cbi-button-action',
			'click': function (ev) {
				ev.target.disabled = true;
				callRefresh().then(function (r) {
					self.renderBody(container, r);
				}).catch(function (e) {
					ui.addNotification(null, E('p', {}, e.message), 'danger');
				}).finally(function () {
					ev.target.disabled = false;
				});
			}
		}, _('Refresh Now'));

		poll.add(function () {
			return callStatus().then(function (r) {
				self.renderBody(container, r);
			});
		}, 5);

		return E('div', { 'class': 'cbi-map' }, [
			E('h2', {}, _('RM520N-GL 5G Modem Overview')),
			E('div', { 'class': 'cbi-map-descr' }, _('Real-time status from the rm520nctl daemon (auto-refreshes every 5s).')),
			E('div', { 'style': 'margin-bottom:12px' }, [refreshBtn]),
			container
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
