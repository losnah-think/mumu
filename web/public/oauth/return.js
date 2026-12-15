const query = new URLSearchParams(location.search)
history.replaceState(null, '', location.pathname)
const state = query.get('state')
if (/^[\da-f]{48}$/.test(state || '')) {
  const channel = new BroadcastChannel('mumu-login-' + state)
  channel.onmessage = event => {
    if (event.data === 'received') {
      channel.close()
      window.close()
    }
  }
  channel.postMessage({ code: query.get('code') })
} else if (query.has('installation_id')) {
  document.getElementById('result').textContent = '편집기의 GitHub 창에서 저장소 새로고침을 눌러 주세요.'
}
