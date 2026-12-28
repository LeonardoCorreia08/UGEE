// UGEE Stella Evolution proxy core.
// Intercepts Stella's libretro video callback, composes each real game frame
// with Enduro Evolution assets, then forwards the HD frame to RetroArch.
// Copyright (c) OpenAI. No ROM data is changed.
#include "libretro_min.h"
#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <utility>
#include <vector>
#ifdef _WIN32
  #define WIN32_LEAN_AND_MEAN
  #define NOMINMAX
  #include <windows.h>
  #define UGEE_EXPORT extern "C" __declspec(dllexport)
  using ModuleHandle = HMODULE;
  using Symbol = FARPROC;
#else
  #include <dlfcn.h>
  #include <unistd.h>
  #define UGEE_EXPORT extern "C" __attribute__((visibility("default")))
  using ModuleHandle = void*;
  using Symbol = void*;
#endif

namespace fs = std::filesystem;
static constexpr unsigned OUT_W = 640;
static constexpr unsigned SCENE_H = 768;
// A primeira linha de gramado em scene-base.png/scene-base.rgb é y=420.
// A pista começa exatamente nessa linha: nunca invade céu ou montanhas.
static constexpr unsigned ROAD_HORIZON_Y = 420;
static constexpr unsigned HUD_H = 144;
static constexpr unsigned OUT_H = SCENE_H + HUD_H;
static constexpr size_t OUT_PIXELS = (size_t)OUT_W * OUT_H;
static constexpr int PIXEL_XRGB8888 = RETRO_PIXEL_FORMAT_XRGB8888;

typedef unsigned (*fn_api_version)(void);
typedef void (*fn_set_environment)(retro_environment_t);
typedef void (*fn_set_video_refresh)(retro_video_refresh_t);
typedef void (*fn_set_audio_sample)(retro_audio_sample_t);
typedef void (*fn_set_audio_sample_batch)(retro_audio_sample_batch_t);
typedef void (*fn_set_input_poll)(retro_input_poll_t);
typedef void (*fn_set_input_state)(retro_input_state_t);
typedef void (*fn_void)(void);
typedef void (*fn_get_system_info)(struct retro_system_info*);
typedef void (*fn_get_system_av_info)(struct retro_system_av_info*);
typedef void (*fn_set_controller_port_device)(unsigned,unsigned);
typedef void (*fn_reset)(void);
typedef void (*fn_run)(void);
typedef size_t (*fn_serialize_size)(void);
typedef bool (*fn_serialize)(void*,size_t);
typedef bool (*fn_unserialize)(const void*,size_t);
typedef void (*fn_cheat_reset)(void);
typedef void (*fn_cheat_set)(unsigned,bool,const char*);
typedef bool (*fn_load_game)(const struct retro_game_info*);
typedef bool (*fn_load_game_special)(unsigned,const struct retro_game_info*,size_t);
typedef void (*fn_unload_game)(void);
typedef unsigned (*fn_get_region)(void);
typedef void* (*fn_get_memory_data)(unsigned);
typedef size_t (*fn_get_memory_size)(unsigned);

struct CoreApi {
  fn_api_version api_version{}; fn_set_environment set_environment{}; fn_set_video_refresh set_video_refresh{};
  fn_set_audio_sample set_audio_sample{}; fn_set_audio_sample_batch set_audio_sample_batch{};
  fn_set_input_poll set_input_poll{}; fn_set_input_state set_input_state{}; fn_void init{},deinit{};
  fn_get_system_info get_system_info{}; fn_get_system_av_info get_system_av_info{};
  fn_set_controller_port_device set_controller_port_device{}; fn_reset reset{}; fn_run run{};
  fn_serialize_size serialize_size{}; fn_serialize serialize{}; fn_unserialize unserialize{};
  fn_cheat_reset cheat_reset{}; fn_cheat_set cheat_set{}; fn_load_game load_game{};
  fn_load_game_special load_game_special{}; fn_unload_game unload_game{}; fn_get_region get_region{};
  fn_get_memory_data get_memory_data{}; fn_get_memory_size get_memory_size{};
};
static CoreApi g_core;
static ModuleHandle g_module{};
#ifdef _WIN32
static ModuleHandle g_self{};
#endif
static retro_environment_t g_front_environment{};
static retro_video_refresh_t g_front_video{};
static retro_audio_sample_t g_front_audio{};
static retro_audio_sample_batch_t g_front_audio_batch{};
static retro_input_poll_t g_front_input_poll{};
static retro_input_state_t g_front_input_state{};
static retro_keyboard_event_t g_inner_keyboard_event{};
static std::atomic_bool g_key_left{false};
static std::atomic_bool g_key_right{false};
static std::atomic_bool g_key_z{false};
// Fallback para frontends que oferecem teclado via input_state, mas não
// disparam RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK de forma consistente.
static std::atomic_bool g_polled_key_left{false};
static std::atomic_bool g_polled_key_right{false};
static std::atomic_bool g_polled_key_z{false};
static bool g_front_keyboard_registered = false;
static bool g_joypad_left = false;
static bool g_joypad_right = false;
static int g_analog_steering = 0;
static int g_input_previous_direction = 0;
static std::atomic_int g_pending_lane_shift{0};
static int g_auto_steering_direction = 0;
static unsigned g_auto_steering_frames = 0;
static constexpr unsigned LANE_STEERING_PULSE_FRAMES = 18;
static int g_pixel_format = RETRO_PIXEL_FORMAT_XRGB8888;
static int g_steering = 0;
static int g_previous_steering = 0;
static constexpr unsigned LANE_TRANSITION_FRAMES = 10;
static constexpr int PLAYER_SPRITE_WIDTH = 154;
static int g_lane_target = 0;       // -1 = faixa esquerda, 0 = central, +1 = direita
static double g_lane_position = 0.0;
static double g_lane_start = 0.0;
static unsigned g_lane_transition_elapsed = LANE_TRANSITION_FRAMES;
static int g_lane_transition_direction = 0;
static bool g_initialized = false;
static bool g_assets_ready = false;
static bool g_assets_attempted = false;
static std::string g_asset_error;
static fs::path g_proxy_dir, g_root_dir, g_assets_dir;
static std::vector<uint8_t> g_scene_rgb;
static std::vector<uint32_t> g_output(OUT_PIXELS, 0xff000000u);
static std::vector<uint32_t> g_source_pixels;
static std::vector<uint8_t> g_component_seen;
static std::vector<int> g_component_queue;

struct Sprite { unsigned w=0,h=0; std::vector<uint8_t> rgba; bool ready=false; };
static Sprite g_player_left,g_player_straight,g_player_right,g_rival_yellow,g_rival_green,g_rival_red,g_rival_silver;
static bool g_have_player_anchor=false;
static double g_last_player_source_x=0.0,g_last_player_source_y=0.0,g_last_player_source_bottom=0.0;
static int g_last_player_width=PLAYER_SPRITE_WIDTH,g_last_player_source_height=PLAYER_SPRITE_WIDTH;
struct ColorSpec { uint8_t r,g,b; unsigned min_area; Sprite* sprite; };

static fs::path module_path() {
#ifdef _WIN32
  wchar_t buf[32768]{}; DWORD n=GetModuleFileNameW(g_self,buf,(DWORD)(sizeof(buf)/sizeof(buf[0])));
  return n ? fs::path(std::wstring(buf,n)) : fs::current_path()/L"ugee_stella_proxy.dll";
#else
  Dl_info info{}; if (dladdr((void*)&module_path,&info) && info.dli_fname) return fs::path(info.dli_fname);
  return fs::current_path()/"ugee_stella_proxy.so";
#endif
}
static void log_line(const std::string& msg) {
  fs::path log;
#ifdef _WIN32
  if(const char* local=std::getenv("LOCALAPPDATA"); local && *local) log=fs::path(local)/"UGEE"/"logs"/"ugee-stella-evolution.log";
#endif
  if(log.empty()) log = g_proxy_dir / "ugee-stella-evolution.log";
  try { if(!log.parent_path().empty()) fs::create_directories(log.parent_path()); } catch(...) {}
  std::ofstream f(log,std::ios::app); if(f) f << msg << "\n";
}
static std::string env_string(const char* key) { const char* v=std::getenv(key); return v?std::string(v):std::string(); }
static bool load_raw_sprite(const fs::path& path, Sprite& out) {
  std::ifstream f(path,std::ios::binary); if(!f) return false;
  char magic[4]{}; uint32_t w=0,h=0; f.read(magic,4); f.read((char*)&w,4); f.read((char*)&h,4);
  if(std::memcmp(magic,"UGR1",4)!=0 || w==0 || h==0 || w>4096 || h>4096) return false;
  const uint64_t bytes=(uint64_t)w*h*4; if(bytes>64ull*1024*1024) return false;
  out.rgba.resize((size_t)bytes); f.read((char*)out.rgba.data(),(std::streamsize)bytes);
  out.w=w; out.h=h; out.ready=f.good() || f.eof(); return out.ready && out.rgba.size()==bytes;
}
static bool load_assets() {
  g_assets_attempted = true;
  const auto dll=fs::absolute(module_path()); g_proxy_dir=dll.parent_path(); log_line(std::string("proxy dll=")+dll.string()+" dir="+g_proxy_dir.string());
  std::string override_dir=env_string("UGEE_ENDURO_ASSETS");
  if(!override_dir.empty()) g_assets_dir=fs::path(override_dir);
  else {
    // RetroArch/cores/ugee_stella_proxy.dll -> UGEE root.
    g_root_dir=g_proxy_dir.parent_path().parent_path();
    g_assets_dir=g_root_dir/"emuladores"/"atari2600"/"evolution"/"enduro"/"live"/"assets";
  }
  std::ifstream scene(g_assets_dir/"scene-base.rgb",std::ios::binary);
  if(!scene) { g_asset_error="scene-base.rgb ausente em "+g_assets_dir.string(); log_line(g_asset_error); return false; }
  g_scene_rgb.resize((size_t)OUT_W*SCENE_H*3); scene.read((char*)g_scene_rgb.data(),(std::streamsize)g_scene_rgb.size());
  if((size_t)scene.gcount()!=g_scene_rgb.size()){g_asset_error="scene-base.rgb incompleto";log_line(g_asset_error);return false;}
  bool ok=true;
  ok &= load_raw_sprite(g_assets_dir/"player-left.rgba",g_player_left);
  ok &= load_raw_sprite(g_assets_dir/"player-straight.rgba",g_player_straight);
  ok &= load_raw_sprite(g_assets_dir/"player-right.rgba",g_player_right);
  ok &= load_raw_sprite(g_assets_dir/"rival-yellow.rgba",g_rival_yellow);
  ok &= load_raw_sprite(g_assets_dir/"rival-green.rgba",g_rival_green);
  ok &= load_raw_sprite(g_assets_dir/"rival-red.rgba",g_rival_red);
  ok &= load_raw_sprite(g_assets_dir/"rival-silver.rgba",g_rival_silver);
  if(!ok){g_asset_error="um ou mais sprites .rgba estão ausentes/inválidos em "+g_assets_dir.string();log_line(g_asset_error);return false;}
  g_assets_ready=true; log_line("Assets Enduro carregados: "+g_assets_dir.string()); return true;
}

static bool load_symbol(const char* name, void** target) {
#ifdef _WIN32
  *target=(void*)GetProcAddress(g_module,name);
#else
  *target=dlsym(g_module,name);
#endif
  if(!*target){log_line(std::string("Símbolo Libretro ausente: ")+name);return false;} return true;
}
static void unload_inner_core() {
  if(g_module) {
#ifdef _WIN32
    FreeLibrary(g_module);
#else
    dlclose(g_module);
#endif
  }
  g_module=nullptr;
  g_core=CoreApi{};
}
static bool open_inner_core() {
  if(g_module) return true;
  if(g_proxy_dir.empty()){const auto dll=fs::absolute(module_path());g_proxy_dir=dll.parent_path();log_line(std::string("proxy dll=")+dll.string()+" dir="+g_proxy_dir.string());}
  fs::path inner;
  std::string override_core=env_string("UGEE_STELLA_CORE");
  if(!override_core.empty()) inner=fs::path(override_core);
  else {
#ifdef _WIN32
    inner=g_proxy_dir/"stella_libretro.dll";
#else
    inner=g_proxy_dir/"stella_libretro.so";
#endif
  }
#ifdef _WIN32
  g_module=LoadLibraryW(inner.wstring().c_str());
#else
  g_module=dlopen(inner.c_str(),RTLD_NOW|RTLD_LOCAL);
#endif
  if(!g_module){g_asset_error="não foi possível carregar Stella em "+inner.string();log_line(g_asset_error);return false;}
  g_core=CoreApi{};
#define LOAD(name) if(!load_symbol("retro_" #name,(void**)&g_core.name)) { \
    log_line("Falha ao resolver exports do Stella; descarregando core incompleto."); \
    unload_inner_core(); return false; }
  LOAD(api_version); LOAD(set_environment); LOAD(set_video_refresh); LOAD(set_audio_sample); LOAD(set_audio_sample_batch);
  LOAD(set_input_poll); LOAD(set_input_state); LOAD(init); LOAD(deinit); LOAD(get_system_info); LOAD(get_system_av_info);
  LOAD(set_controller_port_device); LOAD(reset); LOAD(run); LOAD(serialize_size); LOAD(serialize); LOAD(unserialize);
  LOAD(cheat_reset); LOAD(cheat_set); LOAD(load_game); LOAD(load_game_special); LOAD(unload_game); LOAD(get_region);
  LOAD(get_memory_data); LOAD(get_memory_size);
#undef LOAD
  if(g_core.api_version()!=RETRO_API_VERSION){
    log_line("API Libretro do Stella incompatível; descarregando core.");
    unload_inner_core(); return false;
  }
  return true;
}

static inline uint32_t pack_rgb(unsigned r,unsigned g,unsigned b){return 0xff000000u|((r&255u)<<16)|((g&255u)<<8)|(b&255u);}
static inline void unpack_src(const void* data,unsigned x,unsigned y,size_t pitch,int fmt,uint8_t& r,uint8_t& g,uint8_t& b) {
  const uint8_t* row=(const uint8_t*)data+(size_t)y*pitch;
  if(fmt==RETRO_PIXEL_FORMAT_XRGB8888){uint32_t p;std::memcpy(&p,row+x*4,4);r=(p>>16)&255;g=(p>>8)&255;b=p&255;}
  else if(fmt==RETRO_PIXEL_FORMAT_RGB565){uint16_t p;std::memcpy(&p,row+x*2,2);r=((p>>11)&31)*255/31;g=((p>>5)&63)*255/63;b=(p&31)*255/31;}
  else {uint16_t p;std::memcpy(&p,row+x*2,2);r=((p>>10)&31)*255/31;g=((p>>5)&31)*255/31;b=(p&31)*255/31;}
}
static int detect_curve(const std::vector<uint32_t>& src,unsigned w,unsigned h) {
  if(w<80||h<120)return 0;
  double centers[11]{}; int ys[11]{}; int count=0;
  // Mede a curvatura apenas nas linhas de pista ainda livres dos veículos.
  // Linhas próximas ao jogador contêm pneus/carrocerias cinzas e podem criar
  // uma curva falsa, deslocando visualmente adversários em relação à colisão.
  for(int k=0;k<11;k++){
    unsigned y=(unsigned)(h*(0.40+0.028*k)); if(y>=h*0.70)continue;
    int left=-1,right=-1;
    for(unsigned x=0;x<w;x++){
      uint32_t p=src[(size_t)y*w+x]; int r=(p>>16)&255,g=(p>>8)&255,b=p&255;
      if(std::abs(r-g)<=8 && std::abs(g-b)<=8 && r>=48 && r<=145){if(left<0)left=(int)x;right=(int)x;}
    }
    if(left>=0 && right>=0 && (right-left)<(int)(w*0.9)){
      centers[count]=(left+right)*0.5;ys[count]=(int)y;count++;
    }
  }
  if(count<4)return 0;
  double far_sum=0.0,near_sum=0.0;int far_count=0,near_count=0;
  for(int i=0;i<count;i++){ if(ys[i]<h*.54){far_sum+=centers[i];far_count++;} else {near_sum+=centers[i];near_count++;} }
  if(!far_count||!near_count)return 0;
  double delta=near_sum/near_count-far_sum/far_count;
  if(delta>(double)w*.035)return -1; // curve bends left: road center moves left near the player
  if(delta<-(double)w*.035)return 1;
  return 0;
}
static void blend_pixel(uint32_t& dst,const uint8_t* src) {
  const unsigned a=src[3]; if(!a)return;
  if(a==255){dst=pack_rgb(src[0],src[1],src[2]);return;}
  unsigned dr=(dst>>16)&255,dg=(dst>>8)&255,db=dst&255;
  unsigned r=(src[0]*a+dr*(255-a))/255,g=(src[1]*a+dg*(255-a))/255,b=(src[2]*a+db*(255-a))/255;
  dst=pack_rgb(r,g,b);
}
static void draw_sprite(const Sprite& s,int center_x,int bottom_y,int target_w,int target_h) {
  if(!s.ready||target_w<=0||target_h<=0)return;
  int left=center_x-target_w/2,top=bottom_y-target_h;
  for(int y=0;y<target_h;y++){
    int sy=(int)((int64_t)y*s.h/target_h),dy=top+y;if(dy<0||dy>=(int)OUT_H)continue;
    for(int x=0;x<target_w;x++){
      int dx=left+x;if(dx<0||dx>=(int)OUT_W)continue;
      int sx=(int)((int64_t)x*s.w/target_w);
      const uint8_t* px=&s.rgba[((size_t)sy*s.w+sx)*4];
      blend_pixel(g_output[(size_t)dy*OUT_W+dx],px);
    }
  }
}
static inline double clamp01(double v){return std::max(0.0,std::min(1.0,v));}
static double road_center(double y,int curve){
  const double horizon=(double)ROAD_HORIZON_Y;
  const double t=clamp01((y-horizon)/((double)SCENE_H-horizon));
  return OUT_W*.5+curve*90.0*std::pow(t,1.55);
}
static double road_half(double y){
  const double horizon=(double)ROAD_HORIZON_Y;
  const double t=clamp01((y-horizon)/((double)SCENE_H-horizon));
  return 14.0+230.0*std::pow(t,1.18);
}
static double lane_offset(double y,double lane){
  // Os centros ficam no meio de cada uma das três faixas, nunca sobre as linhas divisórias.
  return (double)lane * road_half(y) * 0.62;
}
static void draw_road(int curve) {
  // A superfície do asfalto nasce no horizonte do gramado (y=420) e
  // permanece no mesmo plano do terreno; não desenhar sobre céu/montanhas.
  for(unsigned y=ROAD_HORIZON_Y;y<SCENE_H;y++){
    double t=clamp01(((double)y-(double)ROAD_HORIZON_Y)/((double)SCENE_H-(double)ROAD_HORIZON_Y));
    double cx=road_center(y,curve),half=road_half(y);
    int left=std::max(0,(int)std::floor(cx-half)),right=std::min((int)OUT_W-1,(int)std::ceil(cx+half));
    for(int x=left;x<=right;x++){
      unsigned stripe=((x/7)+(int)(y/5))&1u;unsigned noise=((x*13u+y*7u)%11u);
      unsigned shade=46u+stripe*3u+noise/5u;g_output[(size_t)y*OUT_W+x]=pack_rgb(shade,54u+noise/6u,62u+noise/7u);
    }
    int kerb=std::max(3,(int)(4+14*t));
    for(int k=0;k<kerb;k++){
      if(left+k<right)g_output[(size_t)y*OUT_W+left+k]=((y/12)&1)?pack_rgb(226,225,214):pack_rgb(192,43,46);
      if(right-k>left)g_output[(size_t)y*OUT_W+right-k]=((y/12)&1)?pack_rgb(226,225,214):pack_rgb(192,43,46);
    }
    // Duas linhas tracejadas dividem o asfalto em três faixas funcionais.
    const int dash=std::max(3,(int)(5+25*t));
    const int gap=std::max(7,(int)(15+34*t));
    const int line_width=std::max(1,(int)(1+2*t));
    for(int divider=1;divider<=2;divider++){
      const int mark_x=(int)std::lround((double)left + (double)(right-left)*divider/3.0);
      const int phase=(int)(SCENE_H-y)+(divider*7);
      if((phase%(dash+gap))<dash){
        for(int dx=0;dx<line_width;dx++){
          const int px=mark_x+dx;
          if(px>left+kerb && px<right-kerb)
            g_output[(size_t)y*OUT_W+px]=pack_rgb(224,228,224);
        }
      }
    }
  }
}

static void update_lane_state(){
  // O pedido é criado no input_poll (estado real do teclado/RetroPad), não na
  // renderização. Isso evita perder a tecla quando o Stella não consulta o D-pad.
  int requested_steps=g_pending_lane_shift.exchange(0,std::memory_order_acq_rel);
  if(requested_steps!=0 && g_lane_transition_elapsed<LANE_TRANSITION_FRAMES){
    // Não interrompe uma manobra no meio; mantém o próximo toque enfileirado.
    g_pending_lane_shift.fetch_add(requested_steps,std::memory_order_release);
    requested_steps=0;
  }
  if(requested_steps!=0){
    const int direction=requested_steps<0?-1:1;
    const int next=std::max(-1,std::min(1,g_lane_target+direction*std::abs(requested_steps)));
    if(next!=g_lane_target){
      g_lane_start=g_lane_position;
      g_lane_target=next;
      g_lane_transition_direction=(next>g_lane_start)?1:-1;
      g_lane_transition_elapsed=0;
      log_line(std::string("Mudança de faixa solicitada: target=")+std::to_string(g_lane_target));
    }
  }
  if(g_lane_transition_elapsed<LANE_TRANSITION_FRAMES){
    ++g_lane_transition_elapsed;
    const double t=(double)g_lane_transition_elapsed/(double)LANE_TRANSITION_FRAMES;
    const double eased=t*t*(3.0-2.0*t);
    g_lane_position=g_lane_start+((double)g_lane_target-g_lane_start)*eased;
    if(g_lane_transition_elapsed>=LANE_TRANSITION_FRAMES){
      g_lane_position=(double)g_lane_target;
      g_lane_transition_direction=0;
      log_line(std::string("Manobra concluída; monoposto voltou à pose traseira reta na faixa ")+std::to_string(g_lane_target));
    }
  }else{
    g_lane_position=(double)g_lane_target;
    g_lane_transition_direction=0;
  }
}

struct Component {int minx,miny,maxx,maxy,area;};
struct SourceRoadProfile {
  double left_slope=0.0, left_intercept=0.0;
  double right_slope=0.0, right_intercept=0.0;
  bool valid=false;
};

static bool is_gray_road_pixel(uint32_t p) {
  const int r=(p>>16)&255,g=(p>>8)&255,b=p&255;
  return std::abs(r-g)<=8 && std::abs(g-b)<=8 && r>=48 && r<=145;
}

static bool fit_line(const std::vector<std::pair<double,double>>& points,double& slope,double& intercept) {
  if(points.size()<4)return false;
  double sx=0.0,sy=0.0,sxx=0.0,sxy=0.0;
  for(const auto& point:points){sx+=point.first;sy+=point.second;sxx+=point.first*point.first;sxy+=point.first*point.second;}
  const double n=(double)points.size();
  const double denom=n*sxx-sx*sx;
  if(std::abs(denom)<1e-9)return false;
  slope=(n*sxy-sx*sy)/denom;
  intercept=(sy-slope*sx)/n;
  return std::isfinite(slope)&&std::isfinite(intercept);
}

// Estima as bordas originais do asfalto antes de os carros cobrirem a pista.
// O perfil é extrapolado até a altura dos veículos para preservar a posição
// lateral usada pelo Stella na detecção de colisão.
static SourceRoadProfile build_source_road_profile(const std::vector<uint32_t>& src,unsigned w,unsigned h) {
  SourceRoadProfile profile{};
  std::vector<std::pair<double,double>> left_points,right_points;
  const unsigned first=(unsigned)(h*.40),last=(unsigned)(h*.69);
  for(unsigned y=first;y<last;y+=2){
    int left=-1,right=-1;
    for(unsigned x=0;x<w;x++){
      if(!is_gray_road_pixel(src[(size_t)y*w+x]))continue;
      if(left<0)left=(int)x;
      right=(int)x;
    }
    if(left<0||right<=left)continue;
    const int span=right-left;
    if(span<(int)(w*.12)||span>(int)(w*.82))continue;
    left_points.emplace_back((double)y,(double)left);
    right_points.emplace_back((double)y,(double)right);
  }
  profile.valid=fit_line(left_points,profile.left_slope,profile.left_intercept)
    &&fit_line(right_points,profile.right_slope,profile.right_intercept);
  return profile;
}

static double source_road_center(const SourceRoadProfile& profile,double y,unsigned w) {
  if(!profile.valid)return (double)w*.5;
  const double left=profile.left_slope*y+profile.left_intercept;
  const double right=profile.right_slope*y+profile.right_intercept;
  if(!std::isfinite(left)||!std::isfinite(right)||right-left<(double)w*.20)
    return (double)w*.5;
  return (left+right)*.5;
}

static int project_source_y(double source_y,unsigned h) {
  const double source_horizon=(double)h*.39;
  const double source_bottom=(double)h*.84;
  const double depth=clamp01((source_y-source_horizon)/(source_bottom-source_horizon));
  // Preserva a separação vertical original. Carros próximos no frame do
  // Stella continuam próximos do jogador no frame remasterizado.
  return (int)std::lround((double)ROAD_HORIZON_Y+depth*((double)SCENE_H-(double)ROAD_HORIZON_Y));
}

static int project_source_x(const SourceRoadProfile& profile,double source_x,double source_y,
                            unsigned source_w,unsigned target_y,int curve) {
  // A conversão horizontal mantém a mesma escala usada pelo frame de origem
  // (160 px -> 640 px). Assim, se o Stella desloca um adversário 8 px, o sprite
  // remasterizado desloca 32 px — não salta para o centro de outra faixa.
  const double source_center=source_road_center(profile,source_y,source_w);
  const double scaled_offset=(source_x-source_center)*(double)OUT_W/(double)source_w;
  return (int)std::lround(road_center((double)target_y,curve)+scaled_offset);
}

static bool collect_color_components(const std::vector<uint32_t>& src,unsigned w,unsigned h,
                                     uint8_t rr,uint8_t gg,uint8_t bb,unsigned min_area,
                                     std::vector<Component>& output) {
  const size_t pixel_count=(size_t)w*h;
  if(g_component_seen.size()!=pixel_count)g_component_seen.resize(pixel_count);
  std::fill(g_component_seen.begin(),g_component_seen.end(),0);
  g_component_queue.clear();
  if(g_component_queue.capacity()<pixel_count/8)g_component_queue.reserve(pixel_count/8);
  bool found=false;
  const unsigned end_y=(unsigned)(h*.86);
  for(unsigned y=0;y<end_y;y++)for(unsigned x=0;x<w;x++){
    const size_t idx=(size_t)y*w+x;
    if(g_component_seen[idx])continue;
    const uint32_t pixel=src[idx];
    if(((pixel>>16)&255)!=rr||((pixel>>8)&255)!=gg||(pixel&255)!=bb){g_component_seen[idx]=1;continue;}
    g_component_queue.clear();g_component_queue.push_back((int)idx);g_component_seen[idx]=1;
    int minx=(int)x,maxx=(int)x,miny=(int)y,maxy=(int)y,area=0;
    for(size_t qi=0;qi<g_component_queue.size();qi++){
      const int value=g_component_queue[qi],px=value%(int)w,py=value/(int)w;
      ++area;minx=std::min(minx,px);maxx=std::max(maxx,px);miny=std::min(miny,py);maxy=std::max(maxy,py);
      for(int dy=-1;dy<=1;dy++)for(int dx=-1;dx<=1;dx++){
        if(!dx&&!dy)continue;
        const int nx=px+dx,ny=py+dy;
        if(nx<0||ny<0||nx>=(int)w||ny>=(int)end_y)continue;
        const size_t next=(size_t)ny*w+(unsigned)nx;
        if(g_component_seen[next])continue;
        g_component_seen[next]=1;
        const uint32_t candidate=src[next];
        if(((candidate>>16)&255)==rr&&((candidate>>8)&255)==gg&&(candidate&255)==bb)
          g_component_queue.push_back((int)next);
      }
    }
    const int bw=maxx-minx+1,bh=maxy-miny+1;
    if(area>=(int)min_area&&bw>=2&&bh>=2&&bw<=40&&bh<=24){
      output.push_back({minx,miny,maxx+1,maxy+1,area});found=true;
    }
  }
  return found;
}

// O Enduro usa o carro claro do jogador na parte inferior do frame original.
// A âncora é lida do próprio frame, não inferida do lane state do compositor.
static bool find_player_component(const std::vector<uint32_t>& src,unsigned w,unsigned h,Component& out) {
  const size_t pixel_count=(size_t)w*h;
  if(g_component_seen.size()!=pixel_count)g_component_seen.resize(pixel_count);
  std::fill(g_component_seen.begin(),g_component_seen.end(),0);
  g_component_queue.clear();
  if(g_component_queue.capacity()<pixel_count/8)g_component_queue.reserve(pixel_count/8);
  const unsigned first=(unsigned)(h*.67),last=std::min(h,(unsigned)(h*.87));
  int best_area=0;
  for(unsigned y=first;y<last;y++)for(unsigned x=0;x<w;x++){
    const size_t idx=(size_t)y*w+x;
    if(g_component_seen[idx])continue;
    const uint32_t pixel=src[idx];
    const int r=(pixel>>16)&255,g=(pixel>>8)&255,b=pixel&255;
    const bool light_gray=r>=150&&r<=235&&std::abs(r-g)<=8&&std::abs(g-b)<=8;
    if(!light_gray){g_component_seen[idx]=1;continue;}
    g_component_queue.clear();g_component_queue.push_back((int)idx);g_component_seen[idx]=1;
    int minx=(int)x,maxx=(int)x,miny=(int)y,maxy=(int)y,area=0;
    for(size_t qi=0;qi<g_component_queue.size();qi++){
      const int value=g_component_queue[qi],px=value%(int)w,py=value/(int)w;
      ++area;minx=std::min(minx,px);maxx=std::max(maxx,px);miny=std::min(miny,py);maxy=std::max(maxy,py);
      for(int dy=-1;dy<=1;dy++)for(int dx=-1;dx<=1;dx++){
        if(!dx&&!dy)continue;
        const int nx=px+dx,ny=py+dy;
        if(nx<0||ny<(int)first||nx>=(int)w||ny>=(int)last)continue;
        const size_t next=(size_t)ny*w+(unsigned)nx;
        if(g_component_seen[next])continue;
        g_component_seen[next]=1;
        const uint32_t candidate=src[next];
        const int cr=(candidate>>16)&255,cg=(candidate>>8)&255,cb=candidate&255;
        if(cr>=150&&cr<=235&&std::abs(cr-cg)<=8&&std::abs(cg-cb)<=8)
          g_component_queue.push_back((int)next);
      }
    }
    const int bw=maxx-minx+1,bh=maxy-miny+1;
    // Rejeita bordas/laterais da pista, que são componentes muito altos.
    if(area>=20&&bw>=5&&bw<=34&&bh>=4&&bh<=22&&area>best_area){
      best_area=area;out={minx,miny,maxx+1,maxy+1,area};
    }
  }
  return best_area>0;
}

static void draw_rivals(const std::vector<uint32_t>& src,unsigned w,unsigned h,int curve,
                        const SourceRoadProfile& road_profile) {
  struct Spec{const char* name;uint8_t r,g,b;unsigned area;Sprite* sprite;};
  Spec specs[]={{"yellow",153,153,32,4,&g_rival_yellow},{"green",126,136,51,4,&g_rival_green},
                {"red",177,59,152,2,&g_rival_red},{"silver",153,123,45,2,&g_rival_silver}};
  unsigned rendered=0;
  for(auto& spec:specs){
    std::vector<Component> components;
    if(!collect_color_components(src,w,h,spec.r,spec.g,spec.b,spec.area,components))continue;
    for(const Component& c:components){
      if(rendered>=12)break;
      const double cx=(c.minx+c.maxx)*.5;
      const double cy=(c.miny+c.maxy)*.5;
      const int bottom=project_source_y((double)c.maxy,h);
      const int top=project_source_y((double)c.miny,h);
      const int x=project_source_x(road_profile,cx,cy,w,(unsigned)bottom,curve);
      // O sprite ocupa exatamente a caixa detectada no frame original. Não
      // adiciona margem artificial: o Stella continua decidindo colisões pelas
      // coordenadas e dimensões do carro original.
      const int source_width=c.maxx-c.minx;
      const int width=std::max(8,std::min(126,(int)std::lround((double)source_width*(double)OUT_W/(double)w)));
      const int height=std::max(8,bottom-top);
      if(env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1"){
        const int out_left=x-width/2,out_top=bottom-height;
        log_line(std::string("collision_visual_box rival=")+spec.name+
          " source_bounds="+std::to_string(c.minx)+","+std::to_string(c.miny)+","+std::to_string(c.maxx)+","+std::to_string(c.maxy)+
          " source_size="+std::to_string(source_width)+"x"+std::to_string(c.maxy-c.miny)+
          " output_bounds="+std::to_string(out_left)+","+std::to_string(out_top)+","+std::to_string(out_left+width)+","+std::to_string(bottom)+
          " output_size="+std::to_string(width)+"x"+std::to_string(height));
      }
      draw_sprite(*spec.sprite,x,bottom,width,height);
      ++rendered;
    }
  }
}

static void draw_ground_shadow(int center_x,int bottom_y,int width){
  // Sombra curta sob os pneus: a base do sprite coincide com o último pixel do asfalto.
  const int rx=std::max(12,width/2-5), ry=7;
  for(int y=bottom_y-ry;y<bottom_y;y++){
    if(y<(int)ROAD_HORIZON_Y||y>=(int)SCENE_H)continue;
    const double ny=((double)(y-(bottom_y-ry))/(double)ry)*2.0-1.0;
    for(int x=center_x-rx;x<=center_x+rx;x++){
      if(x<0||x>=(int)OUT_W)continue;
      const double nx=(double)(x-center_x)/(double)rx;
      if(nx*nx+ny*ny>1.0)continue;
      uint32_t& dst=g_output[(size_t)y*OUT_W+(unsigned)x];
      const uint8_t shadow[4]={8,10,13,58};
      blend_pixel(dst,shadow);
    }
  }
}
static void draw_hud(const std::vector<uint32_t>& src,unsigned w,unsigned h) {
  // O HUD remasterizado mostra apenas a pontuação realmente lida do frame.
  // Não inventa velocidade, marcha ou estágio que o jogo não fornece ao proxy.
  for(unsigned y=SCENE_H;y<OUT_H;y++)for(unsigned x=0;x<OUT_W;x++){
    const bool frame=(x<7||x>OUT_W-8||y<SCENE_H+6||y>OUT_H-7);
    const bool trim=(y<SCENE_H+20||y>OUT_H-18);
    g_output[(size_t)y*OUT_W+x]=frame?pack_rgb(196,43,41):trim?pack_rgb(91,17,22):pack_rgb(12,10,12);
  }
  const unsigned panel_x=54,panel_y=SCENE_H+26,panel_w=532,panel_h=86;
  for(unsigned y=0;y<panel_h;y++)for(unsigned x=0;x<panel_w;x++){
    const bool border=x<4||y<4||x>=panel_w-4||y>=panel_h-4;
    g_output[(size_t)(panel_y+y)*OUT_W+panel_x+x]=border?pack_rgb(238,162,55):pack_rgb(188,119,43);
  }

  // Rótulo SCORE em bitmap 5x7.
  static const uint8_t glyphs[5][7]={
    {15,16,16,14,1,1,30}, {14,17,16,16,16,17,14},
    {14,17,17,17,17,17,14}, {30,17,17,30,20,18,17},
    {31,16,16,30,16,16,31}
  };
  const unsigned scale=3,gx0=82,gy0=panel_y+34;
  for(unsigned c=0;c<5;c++)for(unsigned gy=0;gy<7;gy++)for(unsigned gx=0;gx<5;gx++){
    if((glyphs[c][gy]>>(4-gx))&1u){
      for(unsigned yy=0;yy<scale;yy++)for(unsigned xx=0;xx<scale;xx++)
        g_output[(size_t)(gy0+gy*scale+yy)*OUT_W+gx0+c*18+gx*scale+xx]=pack_rgb(24,18,14);
    }
  }

  // Recorta somente os dígitos do placar original (Enduro 160x228) e amplia
  // por nearest-neighbour para manter as formas da fonte pixelada.
  const unsigned sx0=(unsigned)(w*0.3375),sx1=(unsigned)(w*0.6625);
  const unsigned sy0=(unsigned)(h*0.882),sy1=(unsigned)(h*0.93);
  if(sx1<=sx0||sy1<=sy0)return;
  const unsigned dx0=258,dy0=panel_y+13,dw=286,dh=60;
  for(unsigned y=0;y<dh;y++)for(unsigned x=0;x<dw;x++){
    const unsigned sx=sx0+(uint64_t)x*(sx1-sx0)/dw;
    const unsigned sy=sy0+(uint64_t)y*(sy1-sy0)/dh;
    g_output[(size_t)(dy0+y)*OUT_W+dx0+x]=src[(size_t)std::min(sy,h-1)*w+std::min(sx,w-1)];
  }
}

static void compose_frame(const void* data,unsigned w,unsigned h,size_t pitch) {
  if(!data||data==RETRO_HW_FRAME_BUFFER_VALID||!w||!h||w>2048||h>2048||!g_front_video)return;
  const size_t source_size=(size_t)w*h;
  if(g_source_pixels.size()!=source_size)g_source_pixels.resize(source_size);
  for(unsigned y=0;y<h;y++)for(unsigned x=0;x<w;x++){uint8_t r,g,b;unpack_src(data,x,y,pitch,g_pixel_format,r,g,b);g_source_pixels[(size_t)y*w+x]=pack_rgb(r,g,b);}
  // Copy the generated sky/landscape layer.
  for(unsigned y=0;y<SCENE_H;y++)for(unsigned x=0;x<OUT_W;x++){
    size_t i=((size_t)y*OUT_W+x)*3;g_output[(size_t)y*OUT_W+x]=pack_rgb(g_scene_rgb[i],g_scene_rgb[i+1],g_scene_rgb[i+2]);
  }
  // A geometria da pista vem do jogo. O controle troca a posição entre três
  // faixas discretas; durante a mudança o monoposto inclina e depois volta à
  // vista traseira central, mantendo a nova faixa mesmo após soltar o controle.
  const int track_curve=detect_curve(g_source_pixels,w,h);
  const SourceRoadProfile source_road=build_source_road_profile(g_source_pixels,w,h);
  update_lane_state();
  draw_road(track_curve);
  // Os adversários são desenhados nas coordenadas e na profundidade detectadas
  // no frame original. Não os encaixa à força no centro de uma faixa: o Stella
  // continua sendo a autoridade para a colisão.
  draw_rivals(g_source_pixels,w,h,track_curve,source_road);
  Component player_source{};
  int player_x=OUT_W/2,player_bottom=(int)SCENE_H;
  int player_width=PLAYER_SPRITE_WIDTH;
  int player_height=PLAYER_SPRITE_WIDTH;
  if(find_player_component(g_source_pixels,w,h,player_source)){
    g_last_player_source_x=(player_source.minx+player_source.maxx)*.5;
    g_last_player_source_y=(player_source.miny+player_source.maxy)*.5;
    g_last_player_source_bottom=(double)player_source.maxy;
    g_last_player_width=std::max(8,std::min(132,(int)std::lround((double)(player_source.maxx-player_source.minx)*(double)OUT_W/(double)w)));
    g_last_player_source_height=(int)std::max(8,project_source_y((double)player_source.maxy,h)-project_source_y((double)player_source.miny,h));
    g_have_player_anchor=true;
    if(env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1"){
      log_line("collision_visual_box player source_bounds="+std::to_string(player_source.minx)+","+std::to_string(player_source.miny)+","+std::to_string(player_source.maxx)+","+std::to_string(player_source.maxy)+
        " source_size="+std::to_string(player_source.maxx-player_source.minx)+"x"+std::to_string(player_source.maxy-player_source.miny));
    }
  }
  if(g_have_player_anchor){
    player_bottom=project_source_y(g_last_player_source_bottom,h);
    player_x=project_source_x(source_road,g_last_player_source_x,g_last_player_source_y,w,(unsigned)player_bottom,track_curve);
    player_width=g_last_player_width;
    player_height=g_last_player_source_height;
    static int last_player_x=-1;
    if(last_player_x<0||std::abs(last_player_x-player_x)>=3){
      log_line(std::string("Âncora do jogador sincronizada ao frame Stella: x=")+std::to_string(player_x)+" y="+std::to_string(player_bottom));
      last_player_x=player_x;
    }
  }else{
    // Fallback apenas antes de o primeiro frame com o jogador ser reconhecido.
    player_x=(int)std::lround(road_center(player_bottom,track_curve)+lane_offset(player_bottom,g_lane_position));
    log_line("Aviso: sprite original do jogador ainda não detectado; aguardando primeira âncora válida.");
  }
  Sprite& player=(g_lane_transition_elapsed<LANE_TRANSITION_FRAMES && g_lane_transition_direction<0)?g_player_left:
                 (g_lane_transition_elapsed<LANE_TRANSITION_FRAMES && g_lane_transition_direction>0)?g_player_right:g_player_straight;
  if(g_have_player_anchor&&env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1"){
    const int left=player_x-player_width/2,top=player_bottom-player_height;
    log_line("collision_visual_box player output_bounds="+std::to_string(left)+","+std::to_string(top)+","+std::to_string(left+player_width)+","+std::to_string(player_bottom)+
      " output_size="+std::to_string(player_width)+"x"+std::to_string(player_height));
  }
  draw_ground_shadow(player_x,player_bottom,player_width);
  draw_sprite(player,player_x,player_bottom,player_width,player_height);
  draw_hud(g_source_pixels,w,h);
  g_front_video(g_output.data(),OUT_W,OUT_H,(size_t)OUT_W*4);
}
static int keyboard_steering() {
  const bool left = g_key_left.load(std::memory_order_relaxed);
  const bool right = g_key_right.load(std::memory_order_relaxed);
  if (left == right) return 0;
  return left ? -1 : 1;
}
static void refresh_steering_state() {
  const int keyboard = keyboard_steering();
  if (keyboard != 0) {
    g_steering = keyboard;
    return;
  }
  if (g_analog_steering != 0) {
    g_steering = g_analog_steering;
    return;
  }
  if (g_joypad_left != g_joypad_right) {
    g_steering = g_joypad_left ? -1 : 1;
    return;
  }
  g_steering = 0;
}
static void proxy_keyboard_event(bool down, unsigned keycode, uint32_t character, uint16_t modifiers) {
  if (keycode == RETROK_LEFT) g_key_left.store(down, std::memory_order_relaxed);
  else if (keycode == RETROK_RIGHT) g_key_right.store(down, std::memory_order_relaxed);
  else if (keycode == RETROK_z || keycode == 'Z' || character == 'z' || character == 'Z')
    g_key_z.store(down, std::memory_order_relaxed);

  // Se o core interno também registrou teclado, preserva seu callback original.
  if (g_inner_keyboard_event && g_inner_keyboard_event != proxy_keyboard_event)
    g_inner_keyboard_event(down, keycode, character, modifiers);
}
static void proxy_input_poll(void) {
  if (g_front_input_poll) g_front_input_poll();

  // Lê o teclado diretamente do frontend a cada frame como fallback. Alguns
  // drivers do RetroArch enviam o D-pad mapeado, outros expõem RETRO_DEVICE_KEYBOARD.
  const auto front_state = g_front_input_state;
  const bool polled_left = front_state && front_state(0,RETRO_DEVICE_KEYBOARD,0,RETROK_LEFT)!=0;
  const bool polled_right = front_state && front_state(0,RETRO_DEVICE_KEYBOARD,0,RETROK_RIGHT)!=0;
  const bool polled_z = front_state && front_state(0,RETRO_DEVICE_KEYBOARD,0,RETROK_z)!=0;
  g_polled_key_left.store(polled_left,std::memory_order_relaxed);
  g_polled_key_right.store(polled_right,std::memory_order_relaxed);
  g_polled_key_z.store(polled_z,std::memory_order_relaxed);

  // Também consulta o RetroPad já mapeado pelo retroarch-evolution-<hash>.cfg.
  // A leitura direta garante deslocamento visual mesmo se o core não pedir D-pad.
  g_joypad_left = front_state && front_state(0,RETRO_DEVICE_JOYPAD,0,RETRO_DEVICE_ID_JOYPAD_LEFT)!=0;
  g_joypad_right = front_state && front_state(0,RETRO_DEVICE_JOYPAD,0,RETRO_DEVICE_ID_JOYPAD_RIGHT)!=0;
  const bool left = g_key_left.load(std::memory_order_relaxed) || polled_left || g_joypad_left;
  const bool right = g_key_right.load(std::memory_order_relaxed) || polled_right || g_joypad_right;

  g_analog_steering = 0;
  if(front_state){
    const int16_t analog=front_state(0,RETRO_DEVICE_ANALOG,RETRO_DEVICE_INDEX_ANALOG_LEFT,RETRO_DEVICE_ID_ANALOG_X);
    if(analog < -6000) g_analog_steering=-1;
    else if(analog > 6000) g_analog_steering=1;
  }
  // Teclado/D-pad tem prioridade; se nenhum estiver ativo, usa o analógico.
  const int digital_direction = left==right ? 0 : (left ? -1 : 1);
  const int direction = digital_direction!=0 ? digital_direction : g_analog_steering;
  g_steering = direction;

  // Um flanco de pressionamento gera exatamente uma troca. Manter pressionado
  // não repete; soltar e pressionar de novo permite a próxima faixa.
  if(g_auto_steering_frames>0){
    --g_auto_steering_frames;
    if(g_auto_steering_frames==0)g_auto_steering_direction=0;
  }
  if(direction!=0 && g_input_previous_direction==0){
    g_pending_lane_shift.fetch_add(direction,std::memory_order_release);
    // Mantém o comando no Stella por alguns frames depois do toque. Assim o
    // deslocamento que altera a colisão original acompanha o carro desenhado.
    g_auto_steering_direction=direction;
    g_auto_steering_frames=LANE_STEERING_PULSE_FRAMES;
    log_line(std::string("Entrada de direção detectada no frontend: ")+(direction<0?"ESQUERDA":"DIREITA")+"; pulso Stella="+std::to_string(LANE_STEERING_PULSE_FRAMES)+" frames");
  }
  if(direction!=g_input_previous_direction){
    log_line(std::string("Estado das setas: left=")+(left?"1":"0")+" right="+(right?"1":"0"));
  }
  g_input_previous_direction=direction;
  refresh_steering_state();
}
static void proxy_video_refresh(const void* data,unsigned width,unsigned height,size_t pitch) {
  if(!g_front_video)return;
  if(!g_assets_ready && !g_assets_attempted && !load_assets()){g_front_video(data,width,height,pitch);return;}
  if(!g_assets_ready){g_front_video(data,width,height,pitch);return;}
  compose_frame(data,width,height,pitch);
}
static bool proxy_environment(unsigned cmd,void* data) {
  if(cmd==RETRO_ENVIRONMENT_SET_PIXEL_FORMAT){
    g_pixel_format=RETRO_PIXEL_FORMAT_XRGB8888;int format=RETRO_PIXEL_FORMAT_XRGB8888;
    return g_front_environment?g_front_environment(cmd,&format):false;
  }
  if(cmd==RETRO_ENVIRONMENT_SET_GEOMETRY && data){
    struct retro_game_geometry geom{};geom.base_width=OUT_W;geom.base_height=OUT_H;geom.max_width=OUT_W;geom.max_height=OUT_H;geom.aspect_ratio=(float)OUT_W/(float)OUT_H;
    return g_front_environment?g_front_environment(cmd,&geom):true;
  }
  if(cmd==RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK){
    if(data) g_inner_keyboard_event = static_cast<retro_keyboard_callback*>(data)->callback;
    retro_keyboard_callback callback{proxy_keyboard_event};
    g_front_keyboard_registered = g_front_environment && g_front_environment(cmd, &callback);
    if(!g_front_keyboard_registered) log_line("Frontend não aceitou RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK; teclas diretas indisponíveis.");
    return g_front_keyboard_registered;
  }
  return g_front_environment?g_front_environment(cmd,data):false;
}
static int16_t proxy_input_state(unsigned port,unsigned device,unsigned index,unsigned id) {
  int16_t value=g_front_input_state?g_front_input_state(port,device,index,id):0;
  if(device==RETRO_DEVICE_ANALOG && index==RETRO_DEVICE_INDEX_ANALOG_LEFT && id==RETRO_DEVICE_ID_ANALOG_X){
    if(value < -6000) g_analog_steering=-1;
    else if(value > 6000) g_analog_steering=1;
    else g_analog_steering=0;
    if(g_analog_steering==0 && g_auto_steering_frames>0)
      return (int16_t)(g_auto_steering_direction*32767);
    refresh_steering_state();
    return value;
  }
  if(device==RETRO_DEVICE_JOYPAD){
    if(id==RETRO_DEVICE_ID_JOYPAD_LEFT){
      g_joypad_left = value != 0 || g_key_left.load(std::memory_order_relaxed) || g_polled_key_left.load(std::memory_order_relaxed);
      if(g_joypad_left || (g_auto_steering_frames>0 && g_auto_steering_direction<0)) value = 1;
    } else if(id==RETRO_DEVICE_ID_JOYPAD_RIGHT){
      g_joypad_right = value != 0 || g_key_right.load(std::memory_order_relaxed) || g_polled_key_right.load(std::memory_order_relaxed);
      if(g_joypad_right || (g_auto_steering_frames>0 && g_auto_steering_direction>0)) value = 1;
    } else if(id==RETRO_DEVICE_ID_JOYPAD_B){
      // No Enduro, o botão Fire é o acelerador. Z também é injetado como RetroPad B.
      if(g_key_z.load(std::memory_order_relaxed) || g_polled_key_z.load(std::memory_order_relaxed)) value = 1;
    }
    refresh_steering_state();
    return value;
  }
  if(device==RETRO_DEVICE_KEYBOARD){
    if(id==RETROK_LEFT) return (g_key_left.load(std::memory_order_relaxed)||g_polled_key_left.load(std::memory_order_relaxed)) ? 1 : 0;
    if(id==RETROK_RIGHT) return (g_key_right.load(std::memory_order_relaxed)||g_polled_key_right.load(std::memory_order_relaxed)) ? 1 : 0;
    if(id==RETROK_z) return (g_key_z.load(std::memory_order_relaxed)||g_polled_key_z.load(std::memory_order_relaxed)) ? 1 : 0;
  }
  return value;
}
static void request_hd_geometry(){if(!g_front_environment)return;struct retro_game_geometry g{};g.base_width=OUT_W;g.base_height=OUT_H;g.max_width=OUT_W;g.max_height=OUT_H;g.aspect_ratio=(float)OUT_W/(float)OUT_H;g_front_environment(RETRO_ENVIRONMENT_SET_GEOMETRY,&g);}
static void register_front_keyboard_callback(){
  if(!g_front_environment || g_front_keyboard_registered) return;
  retro_keyboard_callback callback{proxy_keyboard_event};
  g_front_keyboard_registered = g_front_environment(RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK, &callback);
  log_line(g_front_keyboard_registered
    ? "Teclado registrado no frontend: Z acelera; setas trocam de faixa."
    : "Frontend recusou callback de teclado; usar RetroPad/controle.");
}

#ifdef _WIN32
BOOL WINAPI DllMain(HINSTANCE h,DWORD reason,LPVOID){if(reason==DLL_PROCESS_ATTACH){g_self=h;DisableThreadLibraryCalls(h);}return TRUE;}
#endif

UGEE_EXPORT unsigned retro_api_version(void){return RETRO_API_VERSION;}
UGEE_EXPORT void retro_set_environment(retro_environment_t cb){g_front_environment=cb;if(open_inner_core()&&g_core.set_environment)g_core.set_environment(proxy_environment);}
UGEE_EXPORT void retro_set_video_refresh(retro_video_refresh_t cb){g_front_video=cb;if(open_inner_core()&&g_core.set_video_refresh)g_core.set_video_refresh(proxy_video_refresh);}
UGEE_EXPORT void retro_set_audio_sample(retro_audio_sample_t cb){g_front_audio=cb;if(open_inner_core()&&g_core.set_audio_sample)g_core.set_audio_sample(cb);}
UGEE_EXPORT void retro_set_audio_sample_batch(retro_audio_sample_batch_t cb){g_front_audio_batch=cb;if(open_inner_core()&&g_core.set_audio_sample_batch)g_core.set_audio_sample_batch(cb);}
UGEE_EXPORT void retro_set_input_poll(retro_input_poll_t cb){g_front_input_poll=cb;if(open_inner_core()&&g_core.set_input_poll)g_core.set_input_poll(proxy_input_poll);}
UGEE_EXPORT void retro_set_input_state(retro_input_state_t cb){g_front_input_state=cb;if(open_inner_core()&&g_core.set_input_state)g_core.set_input_state(proxy_input_state);}
UGEE_EXPORT void retro_init(void){
  if(!open_inner_core()) return;
  if(!g_assets_ready) load_assets();
  if(g_core.set_environment) g_core.set_environment(proxy_environment);
  register_front_keyboard_callback();
  if(g_front_video&&g_core.set_video_refresh) g_core.set_video_refresh(proxy_video_refresh);
  if(g_front_input_state&&g_core.set_input_state) g_core.set_input_state(proxy_input_state);
  g_core.init();
  g_initialized=true;
}
UGEE_EXPORT void retro_deinit(void){
 if(g_initialized&&g_core.deinit)g_core.deinit();
 g_initialized=false;
 g_key_left.store(false,std::memory_order_relaxed);
 g_key_right.store(false,std::memory_order_relaxed);
 g_key_z.store(false,std::memory_order_relaxed);
 g_joypad_left=false; g_joypad_right=false; g_analog_steering=0; g_steering=0; g_previous_steering=0;
 g_polled_key_left.store(false,std::memory_order_relaxed); g_polled_key_right.store(false,std::memory_order_relaxed); g_polled_key_z.store(false,std::memory_order_relaxed);
 g_input_previous_direction=0; g_pending_lane_shift.store(0,std::memory_order_relaxed);
 g_auto_steering_direction=0; g_auto_steering_frames=0;
 g_have_player_anchor=false; g_last_player_source_x=0.0; g_last_player_source_y=0.0; g_last_player_source_bottom=0.0; g_last_player_width=PLAYER_SPRITE_WIDTH; g_last_player_source_height=PLAYER_SPRITE_WIDTH;
 g_lane_target=0; g_lane_position=0.0; g_lane_start=0.0; g_lane_transition_elapsed=LANE_TRANSITION_FRAMES; g_lane_transition_direction=0;
 g_front_keyboard_registered=false; g_inner_keyboard_event=nullptr;
#ifdef _WIN32
 if(g_module){FreeLibrary(g_module);g_module=nullptr;}
#else
 if(g_module){dlclose(g_module);g_module=nullptr;}
#endif
}
UGEE_EXPORT void retro_get_system_info(struct retro_system_info* info){if(open_inner_core()&&g_core.get_system_info)g_core.get_system_info(info);}
UGEE_EXPORT void retro_get_system_av_info(struct retro_system_av_info* info){if(!open_inner_core()||!g_core.get_system_av_info)return;g_core.get_system_av_info(info);info->geometry.base_width=OUT_W;info->geometry.base_height=OUT_H;info->geometry.max_width=OUT_W;info->geometry.max_height=OUT_H;info->geometry.aspect_ratio=(float)OUT_W/(float)OUT_H;}
UGEE_EXPORT void retro_set_controller_port_device(unsigned port,unsigned device){if(open_inner_core()&&g_core.set_controller_port_device)g_core.set_controller_port_device(port,device);}
UGEE_EXPORT void retro_reset(void){if(open_inner_core()&&g_core.reset)g_core.reset();}
UGEE_EXPORT void retro_run(void){if(open_inner_core()&&g_core.run)g_core.run();}
UGEE_EXPORT size_t retro_serialize_size(void){return open_inner_core()&&g_core.serialize_size?g_core.serialize_size():0;}
UGEE_EXPORT bool retro_serialize(void* data,size_t size){return open_inner_core()&&g_core.serialize?g_core.serialize(data,size):false;}
UGEE_EXPORT bool retro_unserialize(const void* data,size_t size){return open_inner_core()&&g_core.unserialize?g_core.unserialize(data,size):false;}
UGEE_EXPORT void retro_cheat_reset(void){if(open_inner_core()&&g_core.cheat_reset)g_core.cheat_reset();}
UGEE_EXPORT void retro_cheat_set(unsigned index,bool enabled,const char* code){if(open_inner_core()&&g_core.cheat_set)g_core.cheat_set(index,enabled,code);}
UGEE_EXPORT bool retro_load_game(const struct retro_game_info* info){if(!open_inner_core()||!g_core.load_game)return false;bool ok=g_core.load_game(info);if(ok)request_hd_geometry();return ok;}
UGEE_EXPORT bool retro_load_game_special(unsigned type,const struct retro_game_info* info,size_t num){return open_inner_core()&&g_core.load_game_special?g_core.load_game_special(type,info,num):false;}
UGEE_EXPORT void retro_unload_game(void){if(open_inner_core()&&g_core.unload_game)g_core.unload_game();}
UGEE_EXPORT unsigned retro_get_region(void){return open_inner_core()&&g_core.get_region?g_core.get_region():0;}
UGEE_EXPORT void* retro_get_memory_data(unsigned id){return open_inner_core()&&g_core.get_memory_data?g_core.get_memory_data(id):nullptr;}
UGEE_EXPORT size_t retro_get_memory_size(unsigned id){return open_inner_core()&&g_core.get_memory_size?g_core.get_memory_size(id):0;}
