import { createRoot } from 'react-dom/client'

// Existing links open the editor with a query. A bare address shows the introduction.
const params = new URLSearchParams(location.search)
const editor = ['edit', 'example', 'guide', 'live'].some(key => params.has(key))
const root = createRoot(document.getElementById('root')!)
void (editor ? import('./App') : import('./Landing'))
  .then(({ default: View }) => root.render(<View />))
  .catch(() => root.render(<p role="alert">화면을 불러오지 못함 · 새로고침 필요</p>))
