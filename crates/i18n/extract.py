"""Print a native Fluent catalog: extract.py PATH_TO_DESKTOP_SRC_MSEEK en|zh."""

import ast
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

root = Path(sys.argv[1])
english = { (context.findtext('name'), message.findtext('source')): message.findtext('translation')
            for context in ET.parse(root / 'translations/en.ts').findall('context')
            for message in context.findall('message') }


def emit(key, source, translation):
    assert translation and '\n' not in source + translation, key
    print(key, '=', translation if sys.argv[2] == 'en' else source)


for path, name, prefix in [('viewmodels/feedback.py', '_MESSAGES', 'error-'),
                           ('models/regions.py', 'REGIONS', 'region-'),
                           ('viewmodels/overview.py', 'STATE_TITLES', 'status-')]:
    tree = ast.parse((root / path).read_text(encoding='utf-8'))
    mapping = next(node.value for node in tree.body if isinstance(node, ast.Assign)
                   and getattr(node.targets[0], 'id', '') == name)
    for key, call in zip(mapping.keys, mapping.values):
        context, source = map(ast.literal_eval, call.args)
        code = 'ZZ' if isinstance(key, ast.Name) else key.value
        emit(prefix + code, source, english[context, source])

for key, source in [('local_session', '只有在这台电脑上本地登录、正在使用的用户才能使用隧道'),
                    ('connected_unsupported', '已连接，但这个桌面不支持系统代理，仅 GNOME 和 KDE 可用')]:
    emit('error-' + key, source, english['Feedback', source])

for key, source in {'active':'有效', 'expired':'已到期', 'disabled':'已停用',
                    'unusable':'暂不可用', 'not-started':'未开始', 'used-up':'流量已用完',
                    'sign-in-required':'需要重新登录', 'account-disabled':'账户已停用'}.items():
    emit('provider-' + key, source, english['ProviderText', source])

for key, source, translation in [
    ('error-invalid_request', '请求无效', 'Invalid request'),
    ('error-unsupported_protocol_version', '服务协议版本不兼容', 'Incompatible service protocol version'),
    ('error-not_claimed', '尚未取得隧道控制权', 'This session does not control the tunnel'),
    ('error-service_restarting', '服务正在重启', 'The service is restarting'),
    ('error-unknown_subscription', '找不到订阅', 'Subscription not found'),
    ('error-too_many_subscriptions', '订阅数已达上限', 'Subscription limit reached'),
    ('error-internal_error', '服务内部错误', 'Internal service error'),
    ('error-tunnel_failed', '隧道连接失败', 'Tunnel connection failed'),
    ('error-unavailable', '系统服务不可用', 'System service unavailable'),
    ('error-permission_denied', '权限不足', 'Permission denied'),
    ('provider-expiring', '即将到期', 'Expiring soon'), ('provider-low', '流量即将用完', 'Low traffic remaining'),
    ('provider-signed-in', '已登录', 'Signed in'), ('status-stopped', '未连接', 'Disconnected'),
    ('status-recovering', '正在恢复连接', 'Reconnecting'), ('error-operation_failed', '操作失败', 'Operation failed'),
    ('error-credentials_denied', '凭据库拒绝访问', 'Credential store access denied'),
    ('error-credentials_failed', '凭据操作失败', 'Credential operation failed'),
    ('error-secret_service', '无法访问 Secret Service，请检查会话总线和密钥环', 'Secret Service unavailable; check the session bus and keyring'),
    ('detail', '{ $text }：{ $detail }', '{ $text }: { $detail }'),
    ('latency-timeout', '超时', 'Timeout'), ('now', '刚刚', 'just now')]:
    emit(key, source, translation)

for unit, zh in [('minute', '分钟'), ('hour', '小时'), ('day', '天')]:
    if sys.argv[2] == 'en':
        print(f'ago-{unit} = {{ $count ->\n    [one] {{ $count }} {unit} ago\n   *[other] {{ $count }} {unit}s ago\n    }}')
    else:
        print(f'ago-{unit} = {{ $count }} {zh}前')
