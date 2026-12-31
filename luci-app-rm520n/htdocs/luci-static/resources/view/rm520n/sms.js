'use strict';
'require view';
'require rpc';
'require ui';

const callStatus = rpc.declare({
	object: 'rm520nctl',
	method: 'status',
	expect: {}
});

const callSmsList = rpc.declare({
	object: 'rm520nctl',
	method: 'sms_list',
	expect: {}
});

const callSmsSend = rpc.declare({
	object: 'rm520nctl',
	method: 'sms_send',
	params: ['to', 'text'],
	expect: {}
});

const callSmsDelete = rpc.declare({
	object: 'rm520nctl',
	method: 'sms_delete',
	params: ['index'],
	expect: {}
});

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
		return Promise.all([
			callStatus(),
			callSmsList()
		]);
	},

	renderList: function (container, res, simReady) {
		while (container.firstChild)
			container.removeChild(container.firstChild);

		if (!res || !res.ok) {
			const code = (res && res.error) ? res.error.code : '';
			const msg = (code === 'SIM_NOT_READY' || !simReady)
				? _('No SIM card detected; SMS storage cannot be read without a SIM card.')
				: ((res && res.error && res.error.message) ? res.error.message : _('Failed to load SMS messages.'));
			container.appendChild(E('div', { 'class': 'alert-message warning' }, msg));
			return;
		}

		const list = res.data || [];
		if (!list.length) {
			container.appendChild(E('em', {}, _('No SMS messages stored.')));
			return;
		}

		const self = this;
		const tbl = E('table', { 'class': 'table' }, [
			E('tr', { 'class': 'tr table-titles' }, [
				E('th', { 'class': 'th', 'style': 'width:16%' }, _('Sender')),
				E('th', { 'class': 'th', 'style': 'width:22%' }, _('Time')),
				E('th', { 'class': 'th' }, _('Message')),
				E('th', { 'class': 'th right', 'style': 'width:12%' }, _('Action'))
			])
		]);

		list.forEach(function (m) {
			tbl.appendChild(E('tr', { 'class': 'tr' }, [
				E('td', { 'class': 'td left' }, m.sender || '-'),
				E('td', { 'class': 'td left' }, m.timestamp || '-'),
				E('td', { 'class': 'td left', 'style': 'white-space:pre-wrap;word-break:break-word' }, m.text || ''),
				E('td', { 'class': 'td right' }, E('button', {
					'class': 'btn cbi-button-reset',
					'click': function (ev) {
						if (!confirm(_('Delete this SMS message?')))
							return;
						ev.target.disabled = true;
						const ids = (m.indices && m.indices.length) ? m.indices : [m.index];
						Promise.all(ids.map(function (id) { return callSmsDelete(id); }))
							.then(function () { return callSmsList(); })
							.then(function (r) { self.renderList(container, r); })
							.finally(function () { ev.target.disabled = false; });
					}
				}, _('Delete')))
			]));
		});

		container.appendChild(tbl);
	},

	render: function (loaded) {
		const self = this;
		const statusRes = loaded ? loaded[0] : null;
		const initialSms = loaded ? loaded[1] : null;
		const simReady = Boolean(statusRes && statusRes.ok && statusRes.data && statusRes.data.sim === 'ready');

		const listBox = E('div', { 'style': 'margin-top:10px' });
		this.renderList(listBox, initialSms, simReady);

		const toInput = E('input', {
			'class': 'cbi-input-text',
			'style': 'width:260px',
			'placeholder': '10086',
			'disabled': simReady ? null : 'disabled'
		});
		const textInput = E('textarea', {
			'class': 'cbi-input-textarea',
			'style': 'width:100%;min-height:80px',
			'placeholder': _('Enter SMS content (ASCII up to 160 chars, Unicode/Chinese up to 70 chars).'),
			'disabled': simReady ? null : 'disabled'
		});

		const refreshBtn = E('button', {
			'class': 'btn cbi-button-action',
			'disabled': simReady ? null : 'disabled',
			'click': function (ev) {
				if (!simReady) return;
				ev.target.disabled = true;
				Promise.all([callStatus(), callSmsList()])
					.then(function (pair) {
						const ready = Boolean(pair[0] && pair[0].ok && pair[0].data && pair[0].data.sim === 'ready');
						self.renderList(listBox, pair[1], ready);
					})
					.finally(function () { ev.target.disabled = false; });
			}
		}, _('Refresh Inbox'));

		const sendBtn = E('button', {
			'class': 'btn cbi-button-apply',
			'disabled': simReady ? null : 'disabled',
			'click': function (ev) {
				if (!simReady) return;
				const to = toInput.value.trim();
				const text = textInput.value;
				if (!to || !text) {
					ui.addNotification(null, E('p', {}, _('Recipient and message text are required.')), 'warning');
					return;
				}
				ev.target.disabled = true;
				callSmsSend(to, text).then(function (r) {
					showResult(r, _('SMS sent.'));
					if (r && r.ok)
						textInput.value = '';
				}).finally(function () {
					ev.target.disabled = false;
				});
			}
		}, _('Send SMS'));

		const sendSection = E('div', { 'class': 'cbi-section' }, [
			E('h3', {}, _('Send SMS'))
		]);
		if (!simReady) {
			sendSection.appendChild(E('div', { 'class': 'alert-message warning', 'style': 'margin-bottom:10px' },
				_('SIM card is not inserted or not ready. Sending SMS is disabled.')));
		}
		sendSection.appendChild(E('table', { 'class': 'table' }, [
			E('tr', { 'class': 'tr' }, [
				E('td', { 'class': 'td left', 'style': 'width:20%;font-weight:600' }, _('Recipient')),
				E('td', { 'class': 'td left' }, toInput)
			]),
			E('tr', { 'class': 'tr' }, [
				E('td', { 'class': 'td left', 'style': 'font-weight:600;vertical-align:top' }, _('Message')),
				E('td', { 'class': 'td left' }, textInput)
			])
		]));
		sendSection.appendChild(E('div', { 'style': 'margin-top:8px' }, [sendBtn]));

		return E('div', { 'class': 'cbi-map' }, [
			E('h2', {}, _('SMS Messages')),
			E('div', { 'class': 'cbi-map-descr' }, _('Read, send, and delete SMS messages in PDU mode (supports Chinese and concatenated multipart messages).')),
			sendSection,
			E('div', { 'class': 'cbi-section' }, [
				E('h3', {}, _('Inbox')),
				E('div', {}, [refreshBtn]),
				listBox
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
