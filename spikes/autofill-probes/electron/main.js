const { app, BrowserWindow } = require('electron');
app.whenReady().then(() => {
  const w = new BrowserWindow({ width: 500, height: 300, title: 'probe-electron' });
  w.webContents.on('console-message', (e, level, msg) => console.log(e && e.message !== undefined ? e.message : msg));
  w.loadFile('/tmp/probe/form.html');
});
app.on('window-all-closed', () => app.quit());
