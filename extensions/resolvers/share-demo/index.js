globalThis.onResolve = function (ctx) {
  const count = (veloce.storage.get('resolveCount') || 0) + 1;
  veloce.storage.set('resolveCount', count);

  const code = ctx.extractionCode || '无提取码';
  const baseUrl = ctx.url || 'https://example.com/demo-bundle.zip';

  veloce.log('Share demo matched! count=' + count + ' code=' + code);

  return {
    title: '分享示例包（提取码: ' + code + '）',
    items: [
      {
        name: 'demo-part-1.zip',
        url: baseUrl,
        size: 1024 * 1024 * 12,
        selectedByDefault: true
      },
      {
        name: 'demo-readme.txt',
        url: baseUrl + '?part=readme',
        size: 2048,
        selectedByDefault: false
      }
    ],
    note: '已匹配提取码「' + code + '」，本扩展累计解析 ' + count + ' 次（保存在 SQLite 隔离空间）。'
  };
};
