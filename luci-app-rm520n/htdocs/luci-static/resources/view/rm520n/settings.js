'use strict';
'require view';
'require form';
'require rpc';
'require ui';

const callRebootModem = rpc.declare({
	object: 'rm520nctl',
	method: 'reboot_modem',
	expect: {}
});

return view.extend({
	render: function () {
		const m = new form.Map('rm520nctl', _('RM520N-GL Settings'),
			_('Configure the rm520nctl background daemon. Changes reload automatically on Save & Apply.'));

		const s = m.section(form.NamedSection, 'main', 'global', _('Daemon Configuration'));
		s.anonymous = false;

		let o;
		o = s.option(form.Flag, 'enabled', _('Enable Daemon'));
		o.rmempty = false;

		o = s.option(form.Value, 'device', _('AT Serial Device'));
		o.default = '/dev/ttyUSB2';
		o.rmempty = false;

		o = s.option(form.Value, 'baudrate', _('Baudrate'));
		o.datatype = 'uinteger';
		o.default = '115200';
		o.rmempty = false;

		o = s.option(form.Value, 'socket', _('IPC Socket Path'));
		o.default = '/run/rm520nctl.sock';
		o.rmempty = false;

		o = s.option(form.Value, 'poll_interval', _('Poll Interval (seconds)'));
		o.datatype = 'range(1,300)';
		o.default = '5';
		o.rmempty = false;

		o = s.option(form.Value, 'lock_rollback_timeout', _('Cell Lock Auto-Rollback (seconds)'));
		o.datatype = 'range(10,3600)';
		o.default = '120';
		o.rmempty = false;

		o = s.option(form.Flag, 'watchdog_enabled', _('Enable Network Watchdog'));
		o.default = '0';

		o = s.option(form.Value, 'watchdog_target', _('Watchdog Target IP'));
		o.default = '223.5.5.5';
		o.depends('watchdog_enabled', '1');

		o = s.option(form.Value, 'watchdog_interfaces', _('Watchdog Interfaces'));
		o.default = 'wan_5g wan6_5g';
		o.depends('watchdog_enabled', '1');

		o = s.option(form.Value, 'watchdog_interval', _('Watchdog Interval (seconds)'));
		o.datatype = 'range(5,600)';
		o.default = '30';
		o.depends('watchdog_enabled', '1');

		o = s.option(form.Value, 'watchdog_fail_threshold', _('Failure Threshold'));
		o.datatype = 'range(1,20)';
		o.default = '3';
		o.depends('watchdog_enabled', '1');

		o = s.option(form.Value, 'watchdog_cooldown', _('Reboot Cooldown (seconds)'));
		o.datatype = 'range(30,3600)';
		o.default = '300';
		o.depends('watchdog_enabled', '1');

		o = s.option(form.Value, 'watchdog_max_reboots', _('Max Modem Reboots'));
		o.datatype = 'range(0,20)';
		o.default = '3';
		o.depends('watchdog_enabled', '1');

		const ops = m.section(form.NamedSection, 'main', 'global', _('Modem Maintenance'));
		ops.anonymous = false;

		const rebootBtn = ops.option(form.Button, '_reboot', _('Soft Reboot Modem'));
		rebootBtn.inputtitle = _('Reboot (AT+CFUN=1,1)');
		rebootBtn.inputstyle = 'negative';
		rebootBtn.onclick = function () {
			if (!confirm(_('Soft-reboot the RM520N-GL modem? Connectivity will drop briefly.')))
				return;
			return callRebootModem().then(function (r) {
				if (r && r.ok) {
					ui.addNotification(null, E('p', {}, _('Modem reboot command sent.')), 'info');
				} else {
					ui.addNotification(null, E('p', {}, (r && r.error && r.error.message) || _('Reboot failed.')), 'danger');
				}
			});
		};

		return m.render();
	}
});
