import { onRequest } from 'firebase-functions/v2/https'
import exchange from './api/exchange.mjs'

export const mumuGithubLogin = onRequest({
  region: 'asia-northeast3',
  serviceAccount: 'mumu-github-login@' + process.env.GCLOUD_PROJECT + '.iam.gserviceaccount.com',
  secrets: ['MUMU_GITHUB_CLIENT_SECRET'],
  maxInstances: 3, timeoutSeconds: 20, memory: '256MiB', cpu: 'gcf_gen1',
  invoker: 'public',
}, exchange)
