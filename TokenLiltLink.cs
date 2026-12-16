using System;
using System.Text;
using System.Threading;
using System.IO;
using System.Diagnostics;
using System.Runtime.InteropServices;

// Per-user helper. No global input hooks, network calls or access to chat data.
internal class TokenLiltLink {
 internal const string StopTokenLilt=@"Local\TokenLilt.Follow.Close";
 internal const string StopLink=@"Local\TokenLilt.Follow.Stop";
 internal const string Single=@"Local\TokenLilt.Follow";
 static readonly string Dir=AppDomain.CurrentDomain.BaseDirectory;
 delegate bool EnumProc(IntPtr h,IntPtr l);
 [DllImport("user32.dll")]static extern bool EnumWindows(EnumProc cb,IntPtr l);
 [DllImport("user32.dll")]static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")]static extern int GetWindowLong(IntPtr h,int index);
 [DllImport("user32.dll")]static extern IntPtr GetWindow(IntPtr h,int rel);
 [DllImport("user32.dll")]static extern int GetWindowThreadProcessId(IntPtr h,out int pid);
 [DllImport("kernel32.dll")]static extern IntPtr OpenProcess(int access,bool inherit,int pid);
 [DllImport("kernel32.dll")]static extern bool CloseHandle(IntPtr p);
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode)]static extern bool QueryFullProcessImageName(IntPtr p,int flags,StringBuilder path,ref int len);
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode,ExactSpelling=true)]static extern int GetPackageFamilyName(IntPtr p,ref int length,StringBuilder family);
 static int session=Process.GetCurrentProcess().SessionId;
 static IntPtr lastWindow;
 static int lastPid;
 static bool Candidate(IntPtr h){
   return h!=IntPtr.Zero && IsWindowVisible(h) && GetWindow(h,4)==IntPtr.Zero &&
    (GetWindowLong(h,-20)&0x08000080)==0 && (GetWindowLong(h,-16)&0x40000000)==0;
 }
 static bool IsDesktop(int pid){
   IntPtr proc=OpenProcess(0x1000,false,pid);if(proc==IntPtr.Zero)return false;
   try {
    var family=new StringBuilder(256);int length=family.Capacity;
    if(GetPackageFamilyName(proc,ref length,family)!=0 || !String.Equals(family.ToString(),"OpenAI.Codex_2p2nqsd0c76g0",StringComparison.OrdinalIgnoreCase))return false;
    var buf=new StringBuilder(1024);int len=buf.Capacity;
    if(!QueryFullProcessImageName(proc,0,buf,ref len))return false;
    var image=buf.ToString();
    return image.EndsWith(@"\app\ChatGPT.exe",StringComparison.OrdinalIgnoreCase)||image.EndsWith(@"\app\Codex.exe",StringComparison.OrdinalIgnoreCase);
   }finally{CloseHandle(proc);}
 }
 internal static bool DesktopVisible(){
   int pid;
   if(Candidate(lastWindow)&&GetWindowThreadProcessId(lastWindow,out pid)!=0&&pid==lastPid)return true;
   lastWindow=IntPtr.Zero;
   EnumWindows((h,l)=>{
    if(!Candidate(h))return true;
    int owner;
    if(GetWindowThreadProcessId(h,out owner)==0||!IsDesktop(owner))return true;
    lastPid=owner;lastWindow=h;return false;
   },IntPtr.Zero);
   return lastWindow!=IntPtr.Zero;
 }
 internal static bool Running(){
  foreach(var p in Process.GetProcessesByName("TokenLilt")){
   using(p){try{if(p.SessionId==session && String.Equals(p.MainModule.FileName,Path.Combine(Dir,"TokenLilt.exe"),StringComparison.OrdinalIgnoreCase))return true;}catch{}}
  }
  return false;
 }
 internal static bool Signal(string name){
   try{using(var ev=EventWaitHandle.OpenExisting(name))return ev.Set();}catch(WaitHandleCannotBeOpenedException){return false;}
 }
 bool active;int misses;
 internal void Tick(bool visible){
   if(visible){
    misses=0;
    if(active)return;
    if(!Running()){
     string file=Path.Combine(Dir,"TokenLilt.exe");
     if(!File.Exists(file))return;
     using(var started=Process.Start(new ProcessStartInfo(file){UseShellExecute=false,WorkingDirectory=Dir})){}
    }
    active=true;
   }else if(active&&++misses>=2){
    if(!Running()||Signal(StopTokenLilt)){active=false;misses=0;}
   }
 }
 static void Main(string[] args){
   if(args.Length==1&&args[0]=="--stop"){Signal(StopLink);return;}
   if(args.Length==1&&args[0]=="--detect"){Environment.ExitCode=DesktopVisible()?0:1;return;}
   bool first;
   using(var unique=new Mutex(true,Single,out first)){
    if(!first)return;
    using(var stop=new EventWaitHandle(false,EventResetMode.AutoReset,StopLink)){
     var link=new TokenLiltLink();
     do{try{link.Tick(DesktopVisible());}catch{Thread.Sleep(2000);}}while(!stop.WaitOne(800));
    }
   }
 }
}
