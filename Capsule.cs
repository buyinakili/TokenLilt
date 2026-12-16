using System;
using System.IO;
using System.Text;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Windows.Forms;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Runtime.InteropServices;
using Microsoft.Web.WebView2.WinForms;
using Microsoft.Web.WebView2.Core;
class Capsule:Form {
 [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
 [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int width,int height,uint flags);
 [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h,int index);
 [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h,uint flags);
 Form panel=new Form();
 bool moving,held; Point down,origin;
 double[] dualLimits;
 string amount="—";double remaining=-1;
 ToolTip tip=new ToolTip();
 System.Windows.Forms.Timer outside=new System.Windows.Forms.Timer(){Interval=32};
 // Only read appearance fields. Never pass config text to the webview.
 string themeMessage = "";
 Color surface=Color.FromArgb(33,33,33), ink=Color.WhiteSmoke, accent=Color.LightSkyBlue, track=Color.DimGray;
 DateTime lastConfigWrite;
 bool lastSystemDark;
 void RefreshTheme(bool force) {
  try {
   string home = Environment.GetEnvironmentVariable("CODEX_HOME");
   if(String.IsNullOrWhiteSpace(home))
    home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".codex");
   string file = Path.Combine(home, "config.toml");
   DateTime write = File.GetLastWriteTimeUtc(file);
   bool systemDark = Convert.ToInt32(Microsoft.Win32.Registry.GetValue(
    @"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1)) == 0;
   if(!force && write == lastConfigWrite && systemDark == lastSystemDark) return;
   string section = "", mode = "system";
   var colors = new System.Collections.Generic.Dictionary<string,string>();
   if(File.Exists(file)) foreach(string line in File.ReadLines(file)) {
    string text = line.Trim();
    if(text.StartsWith("[")) {
     section = text.Split(']')[0].TrimStart('[').Trim();
     continue;
    }
    if(section != "desktop" && section != "desktop.appearanceDarkChromeTheme" &&
       section != "desktop.appearanceLightChromeTheme") continue;
    var field = System.Text.RegularExpressions.Regex.Match(text,
     @"^(appearanceTheme|surface|ink|accent)\s*=\s*[""'](light|dark|system|#[0-9a-fA-F]{6})[""']\s*(?:#.*)?$");
    if(!field.Success) continue;
    string key = field.Groups[1].Value, value = field.Groups[2].Value;
    if(section == "desktop" && key == "appearanceTheme") mode = value;
    else if(value.StartsWith("#")) colors[section+"."+key] = value;
   }
   bool dark = mode == "dark" || (mode != "light" && systemDark);
   string prefix = dark ? "desktop.appearanceDarkChromeTheme." : "desktop.appearanceLightChromeTheme.";
   Func<string,string,string> pick = (key,fallback) => colors.ContainsKey(prefix+key) ? colors[prefix+key] : fallback;
   string bg = pick("surface",dark?"#212121":"#ffffff");
   string fg = pick("ink",dark?"#ececec":"#202020");
   string highlight = pick("accent",dark?"#80bfff":"#0969da");
   surface = ColorTranslator.FromHtml(bg);
   ink = ColorTranslator.FromHtml(fg);
   accent = ColorTranslator.FromHtml(highlight);
   track = Color.FromArgb((surface.R*4+ink.R)/5,(surface.G*4+ink.G)/5,(surface.B*4+ink.B)/5);
   BackColor = panel.BackColor = view.DefaultBackgroundColor = surface;
   themeMessage = "theme:"+(dark?"dark":"light")+","+bg+","+fg+","+highlight;
   lastConfigWrite = write;
   lastSystemDark = systemDark;
   Post(themeMessage);
   RefreshCapsule();
  } catch (IOException) { /* Retry after an atomic settings update. */ }
    catch (UnauthorizedAccessException) { /* Keep the last readable palette. */ }
 }


 void Pin(){
  if(closing||qa!="")return;
  foreach(var form in new Form[]{this,panel})
   if(form.Visible&&(GetWindowLong(form.Handle,-20)&8)==0)SetWindowPos(form.Handle,new IntPtr(-1),0,0,0,0,0x13);
 }
 static string dir=AppDomain.CurrentDomain.BaseDirectory;
 static string state=Path.Combine(dir,"data");
 static string qa="";
 WebView2 view=new WebView2();
 Process worker;
 NotifyIcon tray=new NotifyIcon();
 string last="";bool open=false,ready=false,closing=false,busy=false;
 Point anchor;float scale;
 int px(int n){return (int)Math.Round(n*scale);}
 [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr hwnd,int message,IntPtr w,IntPtr l);
 void PreviewClick(){
  if(qa=="")return;
  IntPtr pt=new IntPtr((Height/2<<16)|(Width/2));
  SendMessage(Handle,0x201,new IntPtr(1),pt);
  SendMessage(Handle,0x202,IntPtr.Zero,pt);
 }
 static void Log(string msg){try{File.AppendAllText(Path.Combine(state,"status.log"),DateTime.Now+" "+msg+Environment.NewLine);}catch{}}
 [STAThread] static void Main(string[] args){
  try{SetProcessDpiAwarenessContext(new IntPtr(-4));}catch{}
  Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
  Directory.CreateDirectory(state);
  if(args.Length==2&&args[0]=="--preview")qa=Path.GetFullPath(args[1]);
  bool created;
  using(var single=new Mutex(true,"Local\\TokenLiltApp"+(qa!=""?"Preview":""),out created)){
   if(!created){File.WriteAllText(Path.Combine(state,"show"),"1");return;}
   try{Application.Run(new Capsule());}catch(Exception ex){Log(ex.ToString());MessageBox.Show(ex.Message,"TokenLilt");}
  }
 }
 Capsule(){
  Text="TokenLilt · 用量";FormBorderStyle=FormBorderStyle.None;StartPosition=FormStartPosition.Manual;
  BackColor=Color.FromArgb(18,20,26);ShowInTaskbar=false;TopMost=true;AutoScaleMode=AutoScaleMode.None;
  using(Graphics g=CreateGraphics()){scale=g.DpiX/96f;}
  if(qa!="")scale=1;
  var area=Screen.PrimaryScreen.WorkingArea;
  anchor=new Point(area.Right-px(96),area.Top+px(78));
  string loc=Path.Combine(state,"position");
  if(File.Exists(loc))try{var a=File.ReadAllText(loc).Split(',');anchor=new Point(int.Parse(a[0]),int.Parse(a[1]));}catch{}
  Cursor=Cursors.Hand;
  panel.Text="TokenLilt · 用量统计";panel.ShowInTaskbar=false;panel.StartPosition=FormStartPosition.Manual;
  panel.FormBorderStyle=FormBorderStyle.None;panel.BackColor=Color.FromArgb(12,14,19);panel.AutoScaleMode=AutoScaleMode.None;panel.TopMost=true;
  panel.FormClosing+=(s,e)=>{if(!closing&&e.CloseReason==CloseReason.UserClosing){e.Cancel=true;Toggle(false);}};
  panel.Deactivate+=(s,e)=>{if(open&&!closing&&qa=="")BeginInvoke((Action)CheckFocus);};
  Deactivate+=(s,e)=>{if(open&&!closing&&qa=="")BeginInvoke((Action)CheckFocus);};
  outside.Tick+=(s,e)=>{if(open&&!held&&Control.MouseButtons!=MouseButtons.None)DismissOutside(Cursor.Position);};
  Place();
  view.Dock=DockStyle.Fill;view.DefaultBackgroundColor=panel.BackColor;panel.Controls.Add(view);
  RefreshTheme(true);
  var hwnd=panel.Handle;var child=view.Handle;
  tray.Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
  tray.Text="TokenLilt · 用量";tray.Visible=qa=="";
  var menu=new ContextMenuStrip();
  menu.Items.Add("显示 / 收起",null,(s,e)=>Toggle(!open));
  menu.Items.Add("移回主屏幕",null,(s,e)=>{anchor=new Point(Screen.PrimaryScreen.WorkingArea.Right-px(96),Screen.PrimaryScreen.WorkingArea.Top+px(78));Toggle(false);Place();SavePosition();});
  menu.Items.Add("退出",null,(s,e)=>Close());tray.ContextMenuStrip=menu;
  tray.MouseClick+=(s,e)=>{if(e.Button==MouseButtons.Left)Toggle(!open);};
  var timer=new System.Windows.Forms.Timer(){Interval=1500};
  if(qa==""){
   var stop=new EventWaitHandle(false,EventResetMode.AutoReset,@"Local\TokenLilt.Follow.Close");
   var wait=ThreadPool.RegisterWaitForSingleObject(stop,(o,timeout)=>{
    try{BeginInvoke((Action)(()=>{if(!closing)Close();}));}catch(InvalidOperationException){}
   },null,Timeout.Infinite,true);
   FormClosed+=(s,e)=>{wait.Unregister(null);stop.Dispose();};
  }
  timer.Tick+=(s,e)=>{
    RefreshTheme(false);
    if(qa!="")return;
    Pin();
    var path=Path.Combine(state,"show");
    if(File.Exists(path)){try{File.Delete(path);}catch{} Toggle(true);}
    if(!busy&&ready&&worker!=null&&worker.HasExited){busy=true;Post("error");}
  };timer.Start();
  Shown+=async (s,e)=>{try{RefreshCapsule();await Init();}catch(Exception ex){Log(ex.ToString());MessageBox.Show(ex.Message,Text);Close();}};
  FormClosing+=(s,e)=>{closing=true;timer.Stop();outside.Stop();tray.Dispose();tip.Dispose();panel.Dispose();try{if(worker!=null&&!worker.HasExited){worker.StandardInput.Close();if(!worker.WaitForExit(700))worker.Kill();}}catch{}};
 }
 void SavePosition(){if(qa=="")try{File.WriteAllText(Path.Combine(state,"position"),anchor.X+","+anchor.Y);}catch{}}
 static void Round(Form f,int d){
  int w=f.Width,h=f.Height;
  using(var gp=new GraphicsPath()){
   gp.AddArc(0,0,d,d,180,90);gp.AddArc(w-d,0,d,d,270,90);gp.AddArc(w-d,h-d,d,d,0,90);gp.AddArc(0,h-d,d,d,90,90);gp.CloseFigure();
   var old=f.Region;f.Region=new Region(gp);if(old!=null)old.Dispose();
  }
 }
 void Place(){
  var area=Screen.FromPoint(anchor).WorkingArea;
  int w=px(dualLimits!=null ? 110 : 72),h=px(30);
  anchor.X=Math.Max(area.Left,Math.Min(area.Right-w,anchor.X));anchor.Y=Math.Max(area.Top,Math.Min(area.Bottom-h,anchor.Y));
  Bounds=new Rectangle(anchor.X,anchor.Y,w,h);PlacePanel();
 }
 void PlacePanel(){
  var a=Screen.FromControl(this).WorkingArea;int gap=px(5);
  int w=Math.Min(px(500),a.Width-8),h=Math.Min(px(540),a.Height-8);
  int below=a.Bottom-Bottom-gap-3,above=Top-a.Top-gap-3;
  int x=Left+w<=a.Right-3?Left:Right-w;
  int y;
  if(h>Math.Max(below,above)&&Math.Max(Left-a.Left,a.Right-Right)>w+gap+4){
    x=Left-a.Left>w+gap+3?Left-gap-w:Right+gap;y=Top;
  }else{
    h=Math.Min(h,Math.Max(below,above));y=below>=h?Bottom+gap:Top-gap-h;
  }
  var r=new Rectangle(Math.Max(a.Left+3,Math.Min(x,a.Right-w-3)),Math.Max(a.Top+3,Math.Min(y,a.Bottom-h-3)),w,h);
  if(panel.Bounds!=r){panel.Bounds=r;Round(panel,px(22));}
 }
 // A window region clips to whole pixels. Use the bitmap's alpha for the pill edge.
 protected override CreateParams CreateParams {
  get {
   const int WS_EX_LAYERED=0x80000;
   var parameters=base.CreateParams;
   parameters.ExStyle|=WS_EX_LAYERED;
   return parameters;
  }
 }
 [StructLayout(LayoutKind.Sequential,Pack=1)]
 struct BlendFunction { public byte Operation,Flags,Opacity,AlphaFormat; }
 [DllImport("user32.dll",SetLastError=true)]
 static extern bool UpdateLayeredWindow(IntPtr window,IntPtr destinationDC,ref Point position,ref Size size,
  IntPtr sourceDC,ref Point origin,int colorKey,ref BlendFunction blend,int flags);
 [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
 [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr handle);
 [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr handle);
 [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
 void RefreshCapsule(){
  if(!Visible||closing)return;
  using(var image=RenderCapsule()){
   var bitmap=image.GetHbitmap(Color.FromArgb(0));
   var dc=CreateCompatibleDC(IntPtr.Zero);
   var previous=SelectObject(dc,bitmap);
   try{
    var position=Location;
    var size=image.Size;
    var origin=Point.Empty;
    var blend=new BlendFunction{Opacity=255,AlphaFormat=1};
    if(!UpdateLayeredWindow(Handle,IntPtr.Zero,ref position,ref size,dc,ref origin,0,ref blend,2))
     throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
   }finally{
    SelectObject(dc,previous);
    DeleteObject(bitmap);
    DeleteDC(dc);
   }
  }
 }
 void DrawArc(Graphics g,RectangleF circle,float start,float sweep,Color color,float width){
  if(sweep==0)return;
  using(var pen=new Pen(color,width*scale)){
   pen.StartCap=pen.EndCap=LineCap.Round;
   g.DrawArc(pen,circle,start,sweep);
  }
 }
 void DrawLabel(Graphics g,string label,float x,StringAlignment alignment,float size){
  using(var font=new Font("Segoe UI Semibold",size*scale,FontStyle.Regular,GraphicsUnit.Pixel))
  using(var brush=new SolidBrush(ink))
  using(var format=new StringFormat(StringFormat.GenericTypographic)){
   format.Alignment=alignment;
   format.LineAlignment=StringAlignment.Center;
   g.DrawString(label,font,brush,new PointF(x,Height/2f),format);
  }
 }
 void DrawDualLimits(Graphics g){
  float cx=Width/2f, cy=Height/2f, radius=9.75f*scale;
  var circle=new RectangleF(cx-radius,cy-radius,2*radius,2*radius);
  // Mirror the arcs and leave room for their rounded tips at both poles.
  for(int side=0;side<2;side++){
   int direction=side==0?1:-1;
   float start=90+direction*14, sweep=direction*152;
   double value=dualLimits[side];
   Color color=value<=10?Color.FromArgb(246,98,90):side==0?accent:ink;
   DrawArc(g,circle,start,sweep,track,2.6f);
   DrawArc(g,circle,start,sweep*(float)(value/100),color,2.6f);
   string label=value.ToString("0.#",System.Globalization.CultureInfo.InvariantCulture)+"%";
   DrawLabel(g,label,cx-direction*16*scale,side==0?StringAlignment.Far:StringAlignment.Near,12);
  }
 }
 Bitmap RenderCapsule(){
  var image=new Bitmap(Width,Height,PixelFormat.Format32bppPArgb);
  using(var g=Graphics.FromImage(image))
  using(var path=new GraphicsPath())
  using(var fill=new SolidBrush(surface)){
   g.SmoothingMode=SmoothingMode.AntiAlias;
   g.PixelOffsetMode=PixelOffsetMode.Half;
   g.TextRenderingHint=TextRenderingHint.AntiAliasGridFit;
   path.AddArc(0,0,Height,Height,90,180);
   path.AddArc(Width-Height,0,Height,Height,270,180);
   path.CloseFigure();
   g.FillPath(fill,path);
   if(dualLimits!=null)DrawDualLimits(g);
   else{
    float size=17*scale;
    var circle=new RectangleF(7*scale,(Height-size)/2f,size,size);
    DrawArc(g,circle,-90,360,track,2.35f);
    if(remaining>0){
     var color=remaining<=10?Color.FromArgb(255,102,105):remaining<=25?Color.FromArgb(255,181,92):accent;
     DrawArc(g,circle,-90,(float)(remaining*3.6),color,2.35f);
    }
    DrawLabel(g,amount,Width/2f+10*scale,StringAlignment.Center,amount.Length>5?9:amount.Length>4?11:13);
   }
  }
  return image;
 }
 protected override void OnMouseEnter(EventArgs e){
  base.OnMouseEnter(e);
  if(!open&&!held)Post("prepare");
 }
 protected override void OnMouseDown(MouseEventArgs e){
  base.OnMouseDown(e);
  if(e.Button==MouseButtons.Right){tray.ContextMenuStrip.Show(Cursor.Position);return;}
  if(e.Button==MouseButtons.Left){held=true;moving=false;Capture=true;down=Cursor.Position;origin=Location;}
 }
 protected override void OnMouseMove(MouseEventArgs e){
  base.OnMouseMove(e);if(!held)return;
  var p=Cursor.Position;int dx=p.X-down.X,dy=p.Y-down.Y;
  if(!moving&&Math.Max(Math.Abs(dx),Math.Abs(dy))<px(3))return;
  moving=true;anchor=new Point(origin.X+dx,origin.Y+dy);Place();
 }
 protected override void OnMouseUp(MouseEventArgs e){
  base.OnMouseUp(e);if(!held||e.Button!=MouseButtons.Left)return;held=false;Capture=false;
  if(moving){SavePosition();moving=false;if(open)panel.Activate();}else Toggle(!open);
 }
 protected override void OnMouseCaptureChanged(EventArgs e){base.OnMouseCaptureChanged(e);if(!Capture)held=false;}
 bool Inside(Form f,Point p){return f.Visible&&f.Bounds.Contains(p)&&(f.Region==null||f.Region.IsVisible(f.PointToClient(p)));}
 void DismissOutside(Point p){
  if(!open||closing||tray.ContextMenuStrip.Visible||Inside(this,p)||Inside(panel,p))return;
  if(qa==""&&view.ContainsFocus&&GetAncestor(GetForegroundWindow(),3)==Handle&&view.CoreWebView2!=null&&choosing)return;
  Toggle(false);
 }
 bool choosing;
 void CheckFocus(){
  if(!open||closing||held||tray.ContextMenuStrip.Visible)return;
  IntPtr current=GetForegroundWindow(),root=GetAncestor(current,3);
  if(current!=Handle&&current!=panel.Handle&&root!=Handle&&root!=panel.Handle)Toggle(false);
 }
 void Toggle(bool full){
  if(closing)return;
  open=full;choosing=false;
  if(full){PlacePanel();if(!panel.Visible)panel.Show(this);panel.Activate();Pin();Post("open");if(qa=="")outside.Start();}
  else{outside.Stop();panel.Hide();Post("close");}
 }
 void Post(string value){if(ready&&!closing)view.CoreWebView2.PostWebMessageAsString(value);}
 async Task Init(){
  var env=await CoreWebView2Environment.CreateAsync(null,Path.Combine(state,qa==""?"WebView":"PreviewWebView"));
  await view.EnsureCoreWebView2Async(env);var core=view.CoreWebView2;
  core.Settings.AreDefaultContextMenusEnabled=false;core.Settings.AreDevToolsEnabled=false;
  core.Settings.AreBrowserAcceleratorKeysEnabled=false;core.Settings.IsZoomControlEnabled=false;core.Settings.IsStatusBarEnabled=false;
  core.Settings.IsPinchZoomEnabled=false;
  // Keep the original local WebView origin to preserve user preferences across upgrades.
  core.SetVirtualHostNameToFolderMapping("orbit.invalid",Path.Combine(dir,"ui"),CoreWebView2HostResourceAccessKind.Deny);
  core.NavigationStarting+=(s,e)=>{if(e.Uri!="https://orbit.invalid/index.html")e.Cancel=true;};
  core.NewWindowRequested+=(s,e)=>e.Handled=true;
  core.WebMessageReceived+=(s,e)=>{
   if(e.Source!="https://orbit.invalid/index.html")return;string m=e.TryGetWebMessageAsString();
   if(m=="ready"){ready=true;Post(themeMessage);Pin();if(open)Post("open");if(worker==null)StartWorker();else if(last!="")core.PostWebMessageAsJson(last);}
   else if(m=="open"||m=="close")Toggle(m=="open");
   else if(m=="exit")Close();
   else if(m=="refresh"){if(worker!=null&&!worker.HasExited)worker.StandardInput.WriteLine("refresh");else{busy=false;StartWorker();}}
   else if(m.StartsWith("dual:")){
    var values=m.Substring(5).Split(',');
    var next=new double[2];
    if(values.Length!=2)return;
    for(int i=0;i<2;i++){
     if(!double.TryParse(values[i],System.Globalization.NumberStyles.AllowDecimalPoint,System.Globalization.CultureInfo.InvariantCulture,out next[i])
        ||double.IsNaN(next[i])||next[i]<0||next[i]>100)return;
    }
    if(dualLimits!=null&&dualLimits.SequenceEqual(next))return;
    bool resize=dualLimits==null;
    dualLimits=next;
    if(resize)Place();
    RefreshCapsule();
   }
   else if(m.StartsWith("usage:")||m.StartsWith("quota:")){
    string text=m.Substring(6);
    if(dualLimits==null&&text==amount)return;
    if(dualLimits!=null){dualLimits=null;Place();}
    amount=text;remaining=-1;
    double value;
    if(m.StartsWith("quota:")&&double.TryParse(text.TrimEnd('%'),System.Globalization.NumberStyles.Float,
       System.Globalization.CultureInfo.InvariantCulture,out value)&&value>=0&&value<=100)remaining=value;
    RefreshCapsule();
   }
   else if(m=="choosing"||m=="done")choosing=m=="choosing";
   else if(m=="menu")tray.ContextMenuStrip.Show(Cursor.Position);
   else if(m.StartsWith("title:")){tray.Text=m.Substring(6,Math.Min(60,m.Length-6));tip.SetToolTip(this,tray.Text.Replace("TokenLilt · ",""));}
   else if(m.StartsWith("err:"))Log(m.Substring(0,Math.Min(200,m.Length)));
  };
  core.Navigate("https://orbit.invalid/index.html");
 }
 string Node(){
  string file=Path.Combine(dir,"runtime.txt");
  if(File.Exists(file)){var p=File.ReadAllText(file).Trim();if(File.Exists(p))return p;}
  var info=new ProcessStartInfo("powershell.exe","-NoProfile -NonInteractive -Command \"Get-AppxPackage 'OpenAI.CodexPrimaryRuntime*' | Sort-Object Version -Descending | Select-Object -First 1 -ExpandProperty InstallLocation\""){CreateNoWindow=true,UseShellExecute=false,RedirectStandardOutput=true};
  using(var p=Process.Start(info)){string root=p.StandardOutput.ReadToEnd().Trim();string f=Path.Combine(root,@"dependencies\node\bin\node.exe");if(root.Length>0&&File.Exists(f))return f;}
  return "node.exe";
 }
 void StartWorker(){
  last="";
  var psi=new ProcessStartInfo(Node(),"--no-warnings monitor.cjs"){WorkingDirectory=dir,CreateNoWindow=true,UseShellExecute=false,RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true,StandardOutputEncoding=Encoding.UTF8};
  worker=new Process(){StartInfo=psi};
  worker.ErrorDataReceived+=(s,e)=>{if(!String.IsNullOrEmpty(e.Data))Log(e.Data);};
  worker.OutputDataReceived+=(s,e)=>{if(closing||String.IsNullOrEmpty(e.Data))return;
   string data=e.Data;
   try{BeginInvoke((Action)(()=>{if(closing||data==last)return;last=data;view.CoreWebView2.PostWebMessageAsJson(data);
    if(qa!=""&&!busy&&data.Contains("\"loading\":false")){busy=true;Preview();}}));}catch{}
  };
  try{worker.Start();}catch(Exception ex){Log(ex.Message);worker.Dispose();worker=null;Post("error");return;}
  worker.BeginErrorReadLine();worker.BeginOutputReadLine();
 }
 async void Preview(){
  try{
   Directory.CreateDirectory(qa);
   await Task.Delay(200);
   var original=Bounds;
   using(var img=RenderCapsule()){
    img.Save(Path.Combine(qa,"mini.png"),System.Drawing.Imaging.ImageFormat.Png);
   }
   PreviewClick();
   bool clicked=open&&panel.Visible;
   if(!open)Toggle(true);
   foreach(string step in new[]{"stats","calls","monthly","settings"}){
    await Task.Delay(230);
    if(step!="mini")await view.CoreWebView2.ExecuteScriptAsync("window.checkView('"+step+"')");
    await Task.Delay(350);
    using(var f=File.Create(Path.Combine(qa,step+".png")))await view.CoreWebView2.CapturePreviewAsync(CoreWebView2CapturePreviewImageFormat.Png,f);
   }
   string check=await view.CoreWebView2.ExecuteScriptAsync("window.checkAll()");
   bool expanded=open;
   bool stable=Bounds==original&&!panel.Bounds.IntersectsWith(Bounds);
   DismissOutside(new Point(panel.Left+22,panel.Top+20));bool inside=open;
   DismissOutside(new Point(panel.Right+100,panel.Bottom+100));bool dismissed=!open;
   PreviewClick();await Task.Delay(180);bool reopened=open;PreviewClick();
   File.WriteAllText(Path.Combine(qa,"check.txt"),check+" clicked="+clicked+" opened="+expanded+" fixed="+stable+" inside="+inside+" outside="+dismissed+" reopened="+reopened+" closed="+(!open));
  }catch(Exception ex){Log(ex.ToString());}
  Close();
 }
}

