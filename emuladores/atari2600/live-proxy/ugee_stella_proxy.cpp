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
// Adversários podem alcançar a faixa inferior antes de colidir com o jogador.
static constexpr double RIVAL_SCAN_END_RATIO = 0.91;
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
// Direção de correção enviada ao Stella para alcançar o centro da faixa-alvo.
// É recalculada a cada frame com base na posição real do carro na imagem Stella.
static std::atomic_int g_lane_drive_direction{0};
static int g_last_lane_controller_target = 99;
static int g_last_lane_controller_direction = 99;
static int g_pixel_format = RETRO_PIXEL_FORMAT_XRGB8888;
static int g_steering = 0;
static int g_previous_steering = 0;
static constexpr unsigned LANE_TRANSITION_FRAMES = 10;
static constexpr int PLAYER_SPRITE_WIDTH = 154;
static constexpr int PLAYER_MIN_RENDER_WIDTH = 112;
static unsigned g_road_scroll_phase = 0;
static unsigned g_rival_scan_frames = 0;
struct RivalMotionTrack {
  double anchor_x=0.0,anchor_y=0.0,last_x=0.0,last_y=0.0;
  unsigned first_frame=0,last_frame=0,observations=0;
  bool moving_confirmed=false,stationary_expired=false;
};
static std::vector<RivalMotionTrack> g_rival_motion_tracks;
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
static unsigned g_player_anchor_miss_frames=0;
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
struct SourceRoadProfile;
static bool output_road_bounds_at(const SourceRoadProfile& profile,double output_y,
                                  unsigned source_w,unsigned source_h,
                                  double& left,double& right);
static void draw_road(int curve,const SourceRoadProfile& road_profile,unsigned source_w,unsigned source_h) {
  // O asfalto é desenhado com os limites medidos no frame real do Stella. A
  // geometria visual deixa de criar uma pista mais larga/estreita que a pista
  // onde o jogo realmente calcula a direção e as colisões.
  for(unsigned y=ROAD_HORIZON_Y;y<SCENE_H;y++){
    const double t=clamp01(((double)y-(double)ROAD_HORIZON_Y)/((double)SCENE_H-(double)ROAD_HORIZON_Y));
    double measured_left=0.0,measured_right=0.0;
    int left=0,right=0;
    if(output_road_bounds_at(road_profile,(double)y,source_w,source_h,measured_left,measured_right)){
      left=std::max(0,(int)std::floor(measured_left));
      right=std::min((int)OUT_W-1,(int)std::ceil(measured_right));
    }else{
      const double cx=road_center(y,curve),half=road_half(y);
      left=std::max(0,(int)std::floor(cx-half));
      right=std::min((int)OUT_W-1,(int)std::ceil(cx+half));
    }
    if(right<=left)continue;
    for(int x=left;x<=right;x++){
      unsigned texture=((x/7)+(int)(y/5))&1u;unsigned noise=((x*13u+y*7u)%11u);
      unsigned shade=46u+texture*3u+noise/5u;g_output[(size_t)y*OUT_W+x]=pack_rgb(shade,54u+noise/6u,62u+noise/7u);
    }
    const int kerb=std::max(2,(int)std::lround((double)(right-left)*0.035));
    // A fase avança a cada frame: os segmentos vermelho/branco percorrem as
    // zebras em direção ao jogador, criando sensação de movimento contínuo.
    const unsigned kerb_band=((y+g_road_scroll_phase)/12u)&1u;
    const uint32_t kerb_color=kerb_band?pack_rgb(226,225,214):pack_rgb(192,43,46);
    for(int k=0;k<kerb;k++){
      if(left+k<right)g_output[(size_t)y*OUT_W+(unsigned)(left+k)]=kerb_color;
      if(right-k>left)g_output[(size_t)y*OUT_W+(unsigned)(right-k)]=kerb_color;
    }
    // Duas linhas tracejadas dividem o asfalto em três faixas funcionais e
    // também avançam com a perspectiva da pista.
    const int dash=std::max(3,(int)(5+25*t));
    const int gap=std::max(7,(int)(15+34*t));
    const int line_width=std::max(1,(int)(1+2*t));
    for(int divider=1;divider<=2;divider++){
      const int mark_x=(int)std::lround((double)left+(double)(right-left)*divider/3.0);
      const int phase=(int)(SCENE_H-y)+(divider*7)+(int)g_road_scroll_phase;
      if((phase%(dash+gap))<dash){
        for(int dx=0;dx<line_width;dx++){
          const int px=mark_x+dx;
          if(px>left+kerb&&px<right-kerb)
            g_output[(size_t)y*OUT_W+(unsigned)px]=pack_rgb(224,228,224);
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
  // Limites medidos por scanline. O centro/limites locais acompanham curvas e
  // evitam que uma regressão global desloque os carros para fora do asfalto.
  std::vector<double> left_by_y;
  std::vector<double> right_by_y;
  std::vector<uint8_t> valid_by_y;
  bool valid=false;
};

static bool is_gray_road_pixel(uint32_t p) {
  const int r=(p>>16)&255,g=(p>>8)&255,b=p&255;
  return std::abs(r-g)<=8 && std::abs(g-b)<=8 && r>=48 && r<=145;
}

static double median_value(std::vector<double>& values) {
  if(values.empty())return 0.0;
  const size_t middle=values.size()/2;
  std::nth_element(values.begin(),values.begin()+middle,values.end());
  double value=values[middle];
  if((values.size()&1u)==0u){
    std::nth_element(values.begin(),values.begin()+middle-1,values.end());
    value=(value+values[middle-1])*.5;
  }
  return value;
}

// Mede os limites reais em cada linha do frame Stella. A leitura é feita em
// várias profundidades, inclusive perto dos adversários; a suavização mediana
// remove pequenos trechos cinza de pneus/carros sem transformar a curva em reta.
static SourceRoadProfile build_source_road_profile(const std::vector<uint32_t>& src,unsigned w,unsigned h) {
  SourceRoadProfile profile{};
  profile.left_by_y.assign(h,0.0);
  profile.right_by_y.assign(h,0.0);
  profile.valid_by_y.assign(h,0);
  if(w<32||h<64)return profile;

  const unsigned first=std::min(h-1,(unsigned)(h*.38));
  const unsigned last=std::min(h,(unsigned)(h*RIVAL_SCAN_END_RATIO));
  for(unsigned y=first;y<last;y++){
    int left=-1,right=-1,gray_count=0;
    for(unsigned x=0;x<w;x++){
      if(!is_gray_road_pixel(src[(size_t)y*w+x]))continue;
      if(left<0)left=(int)x;
      right=(int)x;
      ++gray_count;
    }
    if(left<0||right<=left)continue;
    const int span=right-left+1;
    const int min_span=std::max(7,(int)std::lround((double)w*.08));
    if(span<min_span||span>(int)std::lround((double)w*.92))continue;
    if(gray_count<std::max(5,(int)std::lround((double)span*.18)))continue;
    profile.left_by_y[y]=(double)left;
    profile.right_by_y[y]=(double)right+1.0;
    profile.valid_by_y[y]=1;
  }

  // Suavização local dos extremos; preserva a mudança gradual do centro da pista.
  std::vector<double> smooth_left=profile.left_by_y;
  std::vector<double> smooth_right=profile.right_by_y;
  for(unsigned y=first;y<last;y++){
    if(!profile.valid_by_y[y])continue;
    std::vector<double> left_values,right_values;
    const unsigned begin=y>2?std::max(first,y-2):first;
    const unsigned end=std::min(last,y+3);
    for(unsigned sample=begin;sample<end;sample++){
      if(!profile.valid_by_y[sample])continue;
      left_values.push_back(profile.left_by_y[sample]);
      right_values.push_back(profile.right_by_y[sample]);
    }
    smooth_left[y]=median_value(left_values);
    smooth_right[y]=median_value(right_values);
  }
  profile.left_by_y.swap(smooth_left);
  profile.right_by_y.swap(smooth_right);
  unsigned valid_rows=0;
  for(unsigned y=first;y<last;y++)if(profile.valid_by_y[y])++valid_rows;
  profile.valid=valid_rows>=std::max(5u,(last-first)/12u);
  return profile;
}

static bool source_road_bounds_at(const SourceRoadProfile& profile,double source_y,unsigned w,
                                  double& left,double& right) {
  if(!profile.valid||profile.valid_by_y.empty())return false;
  const int row=std::max(0,std::min((int)profile.valid_by_y.size()-1,(int)std::lround(source_y)));
  int before=-1,after=-1;
  for(int distance=0;distance<=18&&(before<0||after<0);distance++){
    const int y_before=row-distance,y_after=row+distance;
    if(before<0&&y_before>=0&&profile.valid_by_y[(size_t)y_before])before=y_before;
    if(after<0&&y_after<(int)profile.valid_by_y.size()&&profile.valid_by_y[(size_t)y_after])after=y_after;
  }
  if(before<0&&after<0)return false;
  if(before>=0&&after>=0&&before!=after){
    const double t=(double)(row-before)/(double)(after-before);
    left=profile.left_by_y[(size_t)before]+(profile.left_by_y[(size_t)after]-profile.left_by_y[(size_t)before])*t;
    right=profile.right_by_y[(size_t)before]+(profile.right_by_y[(size_t)after]-profile.right_by_y[(size_t)before])*t;
  }else{
    const int nearest=before>=0?before:after;
    if(std::abs(nearest-row)>8)return false;
    left=profile.left_by_y[(size_t)nearest];
    right=profile.right_by_y[(size_t)nearest];
  }
  const double width=right-left;
  return std::isfinite(left)&&std::isfinite(right)&&left>=0.0&&right<=(double)w
    &&width>=std::max(6.0,(double)w*.08)&&width<=(double)w*.92;
}

static double source_road_center(const SourceRoadProfile& profile,double y,unsigned w) {
  double left=0.0,right=0.0;
  if(!source_road_bounds_at(profile,y,w,left,right))return (double)w*.5;
  return (left+right)*.5;
}

// Converte os limites reais do asfalto do frame Stella para a coordenada do
// compositor. Assim, a pista desenhada, os adversários e o carro do jogador
// usam a mesma geometria, em vez de uma largura aproximada independente.
static bool output_road_bounds_at(const SourceRoadProfile& profile,double output_y,
                                  unsigned source_w,unsigned source_h,
                                  double& left,double& right) {
  if(source_w==0||source_h==0)return false;
  const double depth=clamp01((output_y-(double)ROAD_HORIZON_Y)/
                             ((double)SCENE_H-(double)ROAD_HORIZON_Y));
  const double source_y=(double)source_h*(0.39+depth*(0.84-0.39));
  double source_left=0.0,source_right=0.0;
  if(!source_road_bounds_at(profile,source_y,source_w,source_left,source_right))return false;
  left=source_left*(double)OUT_W/(double)source_w;
  right=source_right*(double)OUT_W/(double)source_w;
  return std::isfinite(left)&&std::isfinite(right)&&right-left>=8.0
      &&left>=0.0&&right<=(double)OUT_W;
}

static bool detect_curve_from_source_profile(const SourceRoadProfile& profile,unsigned w,unsigned h,int& curve) {
  double far_left=0.0,far_right=0.0,near_left=0.0,near_right=0.0;
  if(!source_road_bounds_at(profile,(double)h*.45,w,far_left,far_right)
     ||!source_road_bounds_at(profile,(double)h*.67,w,near_left,near_right))return false;
  const double delta=(near_left+near_right-far_left-far_right)*.5;
  curve=0;
  if(delta>(double)w*.035)curve=-1;
  else if(delta<-(double)w*.035)curve=1;
  return true;
}

static bool source_road_bounds_or_fallback(const SourceRoadProfile& profile,double source_y,
                                           unsigned w,unsigned h,int curve,
                                           double& left,double& right) {
  if(source_road_bounds_at(profile,source_y,w,left,right))return true;
  // Não descarta um adversário só porque uma scanline cinza ficou encoberta
  // por sprites/pixels da pista. Usa a perspectiva conhecida como fallback.
  if(!w||!h)return false;
  const double depth=clamp01((source_y-(double)h*.39)/((double)h*.84-(double)h*.39));
  const int output_y=(int)std::lround((double)ROAD_HORIZON_Y+depth*((double)SCENE_H-(double)ROAD_HORIZON_Y));
  const double scale=(double)w/(double)OUT_W;
  const double center=road_center((double)output_y,curve);
  const double half=road_half((double)output_y);
  left=(center-half)*scale;
  right=(center+half)*scale;
  return std::isfinite(left)&&std::isfinite(right)&&right-left>=std::max(6.0,(double)w*.08)
      &&left>=0.0&&right<=(double)w;
}

// Converte o alvo discreto (-1 esquerda, 0 centro, +1 direita) em direção
// física. O controle observa a hitbox original do Stella e mantém a seta ativa
// somente enquanto o carro ainda não chegou ao centro da faixa escolhida.
// Assim, a arte HD nunca é deslocada separadamente da colisão da ROM.
static void update_lane_steering_controller(const SourceRoadProfile& profile,
                                             double player_source_x,double player_source_y,
                                             unsigned source_w,unsigned source_h,int curve) {
  double road_left=0.0,road_right=0.0;
  if(!source_road_bounds_or_fallback(profile,player_source_y,source_w,source_h,
                                     curve,road_left,road_right)){
    const int previous=g_lane_drive_direction.exchange(0,std::memory_order_acq_rel);
    if(previous!=0)log_line("lane_controller sem limites válidos da pista; direção neutralizada.");
    return;
  }

  const double road_width=road_right-road_left;
  if(!std::isfinite(road_width)||road_width<12.0){
    g_lane_drive_direction.store(0,std::memory_order_release);
    return;
  }

  // Os centros são 1/6, 3/6 e 5/6 da largura útil: três faixas reais,
  // independentes das duas linhas divisórias desenhadas no compositor.
  const double lane_fraction=((double)g_lane_target+1.5)/3.0;
  const double target_x=road_left+road_width*lane_fraction;
  const double error=target_x-player_source_x;
  // Zona morta evita oscilar entre esquerda/direita por variação de 1-2 pixels
  // na detecção da carroceria e mantém o carro dentro do centro da faixa.
  const double deadband=std::max(1.5,road_width*0.055);
  int direction=0;
  if(error>deadband)direction=1;
  else if(error< -deadband)direction=-1;

  const int previous=g_lane_drive_direction.exchange(direction,std::memory_order_acq_rel);
  if(g_last_lane_controller_target!=g_lane_target||previous!=direction||
     g_last_lane_controller_direction!=direction){
    const char* lane=g_lane_target<0?"ESQUERDA":g_lane_target>0?"DIREITA":"CENTRAL";
    const char* drive=direction<0?"LEFT":direction>0?"RIGHT":"NEUTRAL";
    log_line(std::string("lane_controller lane=")+lane+
      " target="+std::to_string(g_lane_target)+
      " current_x="+std::to_string((int)std::lround(player_source_x))+
      " target_x="+std::to_string((int)std::lround(target_x))+
      " error="+std::to_string((int)std::lround(error))+
      " deadband="+std::to_string((int)std::lround(deadband))+
      " drive="+drive);
    g_last_lane_controller_target=g_lane_target;
    g_last_lane_controller_direction=direction;
  }
}

static bool component_is_on_source_road(const SourceRoadProfile& profile,const Component& component,
                                        unsigned w,unsigned h,int curve,
                                        double& road_left,double& road_right,
                                        double& inside_fraction) {
  const double center_y=(component.miny+component.maxy)*.5;
  if(!source_road_bounds_or_fallback(profile,center_y,w,h,curve,road_left,road_right)){
    inside_fraction=0.0;
    return false;
  }
  const double box_left=(double)component.minx;
  const double box_right=(double)component.maxx;
  const double box_width=std::max(1.0,box_right-box_left);
  const double overlap=std::max(0.0,std::min(box_right,road_right)-std::max(box_left,road_left));
  inside_fraction=overlap/box_width;
  const double center=(box_left+box_right)*.5;
  // Admite o carro na borda quando uma parte significativa da sua caixa toca
  // o asfalto. O desenho é mantido dentro da pista no passo de composição.
  const double edge_tolerance=box_width*0.20;
  return center>=road_left-edge_tolerance&&center<=road_right+edge_tolerance
      &&inside_fraction>=0.60;
}

static int clamp_vehicle_center_to_asphalt(int requested_x,int bottom_y,int vehicle_width,int curve,
                                           const SourceRoadProfile& profile,unsigned source_w,unsigned source_h,
                                           int& road_left,int& road_right,bool& clamped) {
  double measured_left=0.0,measured_right=0.0;
  if(output_road_bounds_at(profile,(double)bottom_y,source_w,source_h,measured_left,measured_right)){
    const int kerb=std::max(2,(int)std::lround((measured_right-measured_left)*0.035));
    road_left=(int)std::ceil(measured_left+kerb);
    road_right=(int)std::floor(measured_right-kerb);
  }else{
    const double t=clamp01(((double)bottom_y-(double)ROAD_HORIZON_Y)/((double)SCENE_H-(double)ROAD_HORIZON_Y));
    const double center=road_center((double)bottom_y,curve);
    const double half=road_half((double)bottom_y);
    const int kerb=std::max(3,(int)(4+14*t));
    road_left=(int)std::ceil(center-half+kerb);
    road_right=(int)std::floor(center+half-kerb);
  }
  int width=std::max(8,vehicle_width);
  const int asphalt_width=std::max(8,road_right-road_left);
  width=std::min(width,asphalt_width);
  int min_center=road_left+width/2;
  int max_center=road_right-(width-width/2);
  if(max_center<min_center){
    min_center=max_center=(road_left+road_right)/2;
  }
  const int result=std::max(min_center,std::min(max_center,requested_x));
  clamped=result!=requested_x;
  return result;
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
  // Quando a medição do asfalto está disponível, a saída usa a mesma escala
  // horizontal do frame Stella (160 -> 640 px), mantendo carro e pista alinhados.
  if(profile.valid&&source_w>0)
    return (int)std::lround(source_x*(double)OUT_W/(double)source_w);
  const double source_center=source_road_center(profile,source_y,source_w);
  const double scaled_offset=(source_x-source_center)*(double)OUT_W/(double)source_w;
  return (int)std::lround(road_center((double)target_y,curve)+scaled_offset);
}

static bool pixel_matches_rival_palette(uint32_t pixel,uint8_t rr,uint8_t gg,uint8_t bb) {
  const int r=(pixel>>16)&255,g=(pixel>>8)&255,b=pixel&255;
  // O Stella pode entregar tons ligeiramente diferentes conforme o formato/paleta
  // selecionado no frontend. Uma igualdade RGB exata deixava carros reais invisíveis.
  return std::abs(r-(int)rr)<=16 && std::abs(g-(int)gg)<=16 && std::abs(b-(int)bb)<=16;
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
  const unsigned first_y=(unsigned)(h*.38);
  const unsigned end_y=std::min(h,(unsigned)(h*RIVAL_SCAN_END_RATIO));
  for(unsigned y=first_y;y<end_y;y++)for(unsigned x=0;x<w;x++){
    const size_t idx=(size_t)y*w+x;
    if(g_component_seen[idx])continue;
    const uint32_t pixel=src[idx];
    if(!pixel_matches_rival_palette(pixel,rr,gg,bb)){g_component_seen[idx]=1;continue;}
    g_component_queue.clear();g_component_queue.push_back((int)idx);g_component_seen[idx]=1;
    int minx=(int)x,maxx=(int)x,miny=(int)y,maxy=(int)y,area=0;
    for(size_t qi=0;qi<g_component_queue.size();qi++){
      const int value=g_component_queue[qi],px=value%(int)w,py=value/(int)w;
      ++area;minx=std::min(minx,px);maxx=std::max(maxx,px);miny=std::min(miny,py);maxy=std::max(maxy,py);
      for(int dy=-1;dy<=1;dy++)for(int dx=-1;dx<=1;dx++){
        if(!dx&&!dy)continue;
        const int nx=px+dx,ny=py+dy;
        if(nx<0||ny<(int)first_y||nx>=(int)w||ny>=(int)end_y)continue;
        const size_t next=(size_t)ny*w+(unsigned)nx;
        if(g_component_seen[next])continue;
        g_component_seen[next]=1;
        const uint32_t candidate=src[next];
        if(pixel_matches_rival_palette(candidate,rr,gg,bb))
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

struct RivalCandidate { Component bounds; const char* name; Sprite* sprite; };

static bool is_generic_rival_pixel(uint32_t pixel) {
  const int r=(pixel>>16)&255,g=(pixel>>8)&255,b=pixel&255;
  const int high=std::max(r,std::max(g,b));
  const int low=std::min(r,std::min(g,b));
  const int chroma=high-low;
  const int luminance=(r+g+b)/3;
  // Cores saturadas dos carros e tons metálicos claros; exclui asfalto,
  // divisórias brancas e a maioria dos pixels de textura.
  return (chroma>=28&&high>=72) || (chroma<=16&&luminance>=118&&luminance<=210);
}

static void collect_generic_rival_components(const std::vector<uint32_t>& src,unsigned w,unsigned h,
                                              int curve,const SourceRoadProfile& profile,
                                              std::vector<RivalCandidate>& output) {
  const size_t pixel_count=(size_t)w*h;
  if(g_component_seen.size()!=pixel_count)g_component_seen.resize(pixel_count);
  std::fill(g_component_seen.begin(),g_component_seen.end(),0);
  g_component_queue.clear();
  if(g_component_queue.capacity()<pixel_count/8)g_component_queue.reserve(pixel_count/8);
  const unsigned first_y=std::min(h,(unsigned)(h*.38));
  const unsigned end_y=std::min(h,(unsigned)(h*RIVAL_SCAN_END_RATIO));
  std::vector<double> road_left(h,0.0),road_right(h,0.0);
  std::vector<uint8_t> road_valid(h,0);
  for(unsigned y=first_y;y<end_y;y++)
    road_valid[y]=source_road_bounds_or_fallback(profile,(double)y,w,h,curve,road_left[y],road_right[y])?1:0;

  for(unsigned y=first_y;y<end_y;y++){
    if(!road_valid[y])continue;
    const int x0=std::max(0,(int)std::floor(road_left[y]));
    const int x1=std::min((int)w-1,(int)std::ceil(road_right[y]));
    for(int x=x0;x<=x1;x++){
      const size_t idx=(size_t)y*w+(unsigned)x;
      if(g_component_seen[idx])continue;
      const uint32_t pixel=src[idx];
      if(!is_generic_rival_pixel(pixel)){g_component_seen[idx]=1;continue;}
      g_component_queue.clear();g_component_queue.push_back((int)idx);g_component_seen[idx]=1;
      int minx=x,maxx=x,miny=(int)y,maxy=(int)y,area=0;
      long long sum_r=0,sum_g=0,sum_b=0;
      for(size_t qi=0;qi<g_component_queue.size();qi++){
        const int value=g_component_queue[qi],px=value%(int)w,py=value/(int)w;
        const uint32_t current=src[(size_t)py*w+(unsigned)px];
        const int r=(current>>16)&255,g=(current>>8)&255,b=current&255;
        ++area;sum_r+=r;sum_g+=g;sum_b+=b;
        minx=std::min(minx,px);maxx=std::max(maxx,px);miny=std::min(miny,py);maxy=std::max(maxy,py);
        for(int dy=-1;dy<=1;dy++)for(int dx=-1;dx<=1;dx++){
          if(!dx&&!dy)continue;
          const int nx=px+dx,ny=py+dy;
          if(nx<x0||nx>x1||ny<(int)first_y||ny>=(int)end_y)continue;
          const size_t next=(size_t)ny*w+(unsigned)nx;
          if(g_component_seen[next])continue;
          g_component_seen[next]=1;
          if(!road_valid[(size_t)ny])continue;
          const uint32_t candidate=src[next];
          if(is_generic_rival_pixel(candidate))g_component_queue.push_back((int)next);
        }
      }
      const int bw=maxx-minx+1,bh=maxy-miny+1;
      if(area<6||bw<3||bh<3||bw>40||bh>24)continue;
      const double fill=(double)area/(double)(bw*bh);
      const double aspect=(double)bw/(double)bh;
      const int mean_r=(int)(sum_r/area),mean_g=(int)(sum_g/area),mean_b=(int)(sum_b/area);
      const int mean_chroma=std::max(mean_r,std::max(mean_g,mean_b))-
                            std::min(mean_r,std::min(mean_g,mean_b));
      // Componentes quase neutros incluem as linhas tracejadas da pista. Só
      // aceitamos prata/cinza quando a forma tem largura, altura, densidade e
      // proporção de carro; traços verticais nunca viram monopostos HD.
      if(mean_chroma<=22){
        if(area<14||bw<5||bh<4||aspect<0.85||aspect>2.8||fill<0.22)continue;
      }else{
        if(area<6||bw<3||bh<3||aspect<0.55||aspect>3.2||fill<0.10)continue;
      }
      const double cx=(minx+maxx+1)*0.5,cy=(miny+maxy+1)*0.5;
      double local_left=0.0,local_right=0.0;
      if(!source_road_bounds_or_fallback(profile,cy,w,h,curve,local_left,local_right))continue;
      const double overlap=std::max(0.0,std::min((double)maxx+1,local_right)-std::max((double)minx,local_left));
      if(cx<local_left-(double)bw*0.20||cx>local_right+(double)bw*0.20||overlap/(double)bw<0.60)continue;

      const char* name="silver";Sprite* sprite=&g_rival_silver;
      if(mean_g>=mean_r*1.03&&mean_g>mean_b*1.15){name="green";sprite=&g_rival_green;}
      else if(mean_r>mean_g*1.25&&mean_r>mean_b*1.05){name="red";sprite=&g_rival_red;}
      else if(mean_r>mean_b*1.35&&mean_g>mean_b*1.35){name="yellow";sprite=&g_rival_yellow;}
      output.push_back({{minx,miny,maxx+1,maxy+1,area},name,sprite});
    }
  }
}

// Uma ocorrência isolada não pode manter um carro falso no cenário. Os
// candidatos são observados quadro a quadro: um adversário válido precisa
// avançar na tela (Y) ou deslocar-se lateralmente. O sprite é desenhado apenas
// com a observação atual; não existe cache que mantenha um carro antigo visível.
static bool rival_candidate_is_current_and_moving(const Component& c) {
  const unsigned frame_id=g_rival_scan_frames+1u;
  const double cx=((double)c.minx+(double)c.maxx)*0.5;
  const double cy=((double)c.miny+(double)c.maxy)*0.5;
  const double width=(double)std::max(1,c.maxx-c.minx);
  const double height=(double)std::max(1,c.maxy-c.miny);

  // Se o objeto deixou de ser observado por mais de 3 frames, a identidade
  // anterior expirou. Uma reaparição cria uma observação nova e não ressuscita
  // um sprite antigo.
  g_rival_motion_tracks.erase(
      std::remove_if(g_rival_motion_tracks.begin(),g_rival_motion_tracks.end(),
        [&](const RivalMotionTrack& track){return frame_id-track.last_frame>3u;}),
      g_rival_motion_tracks.end());

  size_t best_index=g_rival_motion_tracks.size();
  double best_score=1.0e30;
  for(size_t i=0;i<g_rival_motion_tracks.size();++i){
    const RivalMotionTrack& track=g_rival_motion_tracks[i];
    const double dx=std::abs(cx-track.last_x);
    const double dy=std::abs(cy-track.last_y);
    const double limit_x=std::max(9.0,width*1.5);
    const double limit_y=std::max(10.0,height*1.8);
    if(dx>limit_x||dy>limit_y)continue;
    const double score=dx/limit_x+dy/limit_y;
    if(score<best_score){best_score=score;best_index=i;}
  }

  if(best_index==g_rival_motion_tracks.size()){
    RivalMotionTrack track{};
    track.anchor_x=track.last_x=cx;
    track.anchor_y=track.last_y=cy;
    track.first_frame=track.last_frame=frame_id;
    track.observations=1;
    g_rival_motion_tracks.push_back(track);
    return true; // primeira observação: mostra o veículo imediatamente
  }

  RivalMotionTrack& track=g_rival_motion_tracks[best_index];
  if(track.last_frame!=frame_id){
    ++track.observations;
    const double forward_delta=cy-track.anchor_y;
    const double lateral_delta=std::abs(cx-track.anchor_x);
    if(forward_delta>=0.85 || lateral_delta>=std::max(2.4,width*0.18))
      track.moving_confirmed=true;
    track.last_x=cx;
    track.last_y=cy;
    track.last_frame=frame_id;
  }

  const unsigned age=frame_id-track.first_frame+1u;
  constexpr unsigned MAX_STATIONARY_RIVAL_FRAMES=24u;
  if(!track.moving_confirmed&&age>=MAX_STATIONARY_RIVAL_FRAMES){
    if(!track.stationary_expired&&env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1")
      log_line("rival_candidate_suppressed stationary age_frames="+std::to_string(age)+
        " source_bounds="+std::to_string(c.minx)+","+std::to_string(c.miny)+","+
        std::to_string(c.maxx)+","+std::to_string(c.maxy));
    track.stationary_expired=true;
  }
  return !track.stationary_expired;
}

static void draw_rivals(const std::vector<uint32_t>& src,unsigned w,unsigned h,int curve,
                        const SourceRoadProfile& road_profile,const Component* player_source,
                        int player_output_width) {
  struct Spec{const char* name;uint8_t r,g,b;unsigned area;Sprite* sprite;};
  Spec specs[]={{"yellow",153,153,32,4,&g_rival_yellow},{"green",126,136,51,4,&g_rival_green},
                {"red",177,59,152,2,&g_rival_red},{"silver",153,123,45,2,&g_rival_silver}};
  unsigned rendered=0,scanned=0,rejected=0;
  std::vector<Component> rendered_bounds;
  auto overlaps_rendered=[&](const Component& c){
    for(const Component& old:rendered_bounds){
      const int iw=std::max(0,std::min(c.maxx,old.maxx)-std::max(c.minx,old.minx));
      const int ih=std::max(0,std::min(c.maxy,old.maxy)-std::max(c.miny,old.miny));
      const int inter=iw*ih;
      const int smaller=std::min((c.maxx-c.minx)*(c.maxy-c.miny),(old.maxx-old.minx)*(old.maxy-old.miny));
      if(smaller>0&&(double)inter/(double)smaller>=0.35)return true;
    }
    return false;
  };
  auto is_same_player_component=[&](const Component& c){
    if(!player_source)return false;
    const int iw=std::max(0,std::min(c.maxx,player_source->maxx)-std::max(c.minx,player_source->minx));
    const int ih=std::max(0,std::min(c.maxy,player_source->maxy)-std::max(c.miny,player_source->miny));
    const double inter=(double)iw*(double)ih;
    const double area_c=(double)(c.maxx-c.minx)*(double)(c.maxy-c.miny);
    const double area_p=(double)(player_source->maxx-player_source->minx)*
                        (double)(player_source->maxy-player_source->miny);
    const double union_area=area_c+area_p-inter;
    if(union_area<=0.0)return false;
    const double iou=inter/union_area;
    const double cx=(c.minx+c.maxx)*0.5,cy=(c.miny+c.maxy)*0.5;
    const double px=(player_source->minx+player_source->maxx)*0.5;
    const double py=(player_source->miny+player_source->maxy)*0.5;
    const double tolerance_x=std::max(2.0,(double)(player_source->maxx-player_source->minx)*0.20);
    const double tolerance_y=std::max(2.0,(double)(player_source->maxy-player_source->miny)*0.20);
    // Só descarta o mesmo componente metálico do próprio monoposto. A regra
    // antiga descartava qualquer rival com apenas 20% de sobreposição ao player,
    // escondendo justamente o adversário no instante em que os carros se tocavam.
    return iou>=0.55&&std::abs(cx-px)<=tolerance_x&&std::abs(cy-py)<=tolerance_y;
  };
  auto draw_candidate=[&](const char* name,Sprite* sprite,const Component& c,const char* detector){
    ++scanned;
    if(rendered>=16||overlaps_rendered(c))return;
    // Só a busca genérica prateada pode confundir os reflexos do player com
    // outro carro. Candidatos coloridos (ou a paleta calibrada) nunca são
    // eliminados por estarem junto da caixa do jogador: isso pode ser o impacto.
    if(std::strcmp(detector,"generic")==0&&std::strcmp(name,"silver")==0&&is_same_player_component(c)){
      if(env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1")
        log_line(std::string("rival_candidate_ignored same_player_component source_bounds=")+
          std::to_string(c.minx)+","+std::to_string(c.miny)+","+std::to_string(c.maxx)+","+std::to_string(c.maxy));
      return;
    }
    double source_left=0.0,source_right=0.0,inside_fraction=0.0;
    if(!component_is_on_source_road(road_profile,c,w,h,curve,source_left,source_right,inside_fraction)){
      ++rejected;
      if(env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1")
        log_line(std::string("collision_vehicle_rejected offroad color=")+name+
          " source_bounds="+std::to_string(c.minx)+","+std::to_string(c.miny)+","+std::to_string(c.maxx)+","+std::to_string(c.maxy)+
          " source_road="+std::to_string((int)std::lround(source_left))+","+std::to_string((int)std::lround(source_right))+
          " inside_fraction="+std::to_string(inside_fraction));
      return;
    }
    if(!rival_candidate_is_current_and_moving(c))return;
    const double cx=(c.minx+c.maxx)*0.5,cy=(c.miny+c.maxy)*0.5;
    const int bottom=project_source_y((double)c.maxy,h);
    const int top=project_source_y((double)c.miny,h);
    const int requested_x=project_source_x(road_profile,cx,cy,w,(unsigned)bottom,curve);
    const int source_width=c.maxx-c.minx;

    // A profundidade do rival é medida em relação à linha inferior real do
    // jogador detectada pelo Stella. No horizonte o carro começa minúsculo;
    // ao se aproximar cresce continuamente até quase a largura do monoposto HD.
    // Não existe largura mínima fixa baseada na faixa: ela fazia os rivais
    // parecerem já próximos e tirava tempo de reação para desviar.
    int player_source_width=0;
    int player_reference_bottom=(int)SCENE_H-78;
    if(player_source){
      player_source_width=std::max(1,player_source->maxx-player_source->minx);
      player_reference_bottom=project_source_y((double)player_source->maxy,h);
    }
    const double player_depth_span=std::max(1.0,(double)player_reference_bottom-(double)ROAD_HORIZON_Y);
    const double depth=clamp01(((double)bottom-(double)ROAD_HORIZON_Y)/player_depth_span);
    const double perspective_factor=0.045+0.925*std::pow(depth,1.72);
    double road_output_left=0.0,road_output_right=0.0;
    if(!output_road_bounds_at(road_profile,(double)bottom,w,h,road_output_left,road_output_right)){
      road_output_left=road_center((double)bottom,curve)-road_half((double)bottom);
      road_output_right=road_center((double)bottom,curve)+road_half((double)bottom);
    }
    const double lane_width=std::max(8.0,(road_output_right-road_output_left)/3.0);
    const double depth_width=std::max(7.0,(double)std::max(1,player_output_width)*perspective_factor);
    const double max_lane_width=lane_width*0.94;
    const double perspective_width=std::min(depth_width,max_lane_width);
    int width=std::max(7,std::min(154,(int)std::lround(perspective_width)));
    int height=std::max(10,bottom-top);
    double sprite_aspect=0.0;
    if(sprite&&sprite->ready&&sprite->w>0&&sprite->h>0){
      sprite_aspect=(double)sprite->h/(double)sprite->w;
      height=std::max(6,std::min(150,(int)std::lround((double)width*sprite_aspect)));
    }
    int road_left=0,road_right=0;bool was_clamped=false;
    const int x=clamp_vehicle_center_to_asphalt(requested_x,bottom,width,curve,road_profile,w,h,
                                                road_left,road_right,was_clamped);
    // A caixa é limitada ao asfalto na profundidade do próprio adversário.
    const int asphalt_width=std::max(8,road_right-road_left);
    width=std::min(width,asphalt_width);
    if(env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1"){
      const int out_left=x-width/2,out_top=bottom-height;
      log_line(std::string("collision_visual_box rival=")+name+
        " source_bounds="+std::to_string(c.minx)+","+std::to_string(c.miny)+","+std::to_string(c.maxx)+","+std::to_string(c.maxy)+
        " source_size="+std::to_string(source_width)+"x"+std::to_string(c.maxy-c.miny)+
        " output_bounds="+std::to_string(out_left)+","+std::to_string(out_top)+","+std::to_string(out_left+width)+","+std::to_string(bottom)+
        " output_size="+std::to_string(width)+"x"+std::to_string(height)+
        " scale_mode=depth_to_player_perspective"+
        " player_source_width="+std::to_string(player_source_width)+
        " player_output_width="+std::to_string(player_output_width)+
        " depth="+std::to_string(depth)+
        " perspective_factor="+std::to_string(perspective_factor)+
        " player_reference_bottom="+std::to_string(player_reference_bottom)+
        " lane_width="+std::to_string((int)std::lround(lane_width))+
        " rival_sprite_aspect="+std::to_string(sprite_aspect)+
        " source_road="+std::to_string((int)std::lround(source_left))+","+std::to_string((int)std::lround(source_right))+
        " inside_fraction="+std::to_string(inside_fraction)+
        " output_road="+std::to_string(road_left)+","+std::to_string(road_right)+
        " clamped="+(was_clamped?"1":"0")+
        " detector="+detector+
        " draw_layer=after_player");
    }
    draw_sprite(*sprite,x,bottom,width,height);
    rendered_bounds.push_back(c);
    ++rendered;
  };

  // Primeiro procura a caixa mais completa do veículo no asfalto. Se o detector
  // por cor rodasse antes, uma pequena mancha de cor poderia reservar a caixa e
  // fazer o detector genérico descartar a carroceria inteira como duplicata.
  std::vector<RivalCandidate> generic_candidates;
  collect_generic_rival_components(src,w,h,curve,road_profile,generic_candidates);
  for(const RivalCandidate& candidate:generic_candidates)
    draw_candidate(candidate.name,candidate.sprite,candidate.bounds,"generic");

  // As quatro cores calibradas são o fallback para sprites fragmentados ou
  // parcialmente encobertos que não formem um componente genérico completo.
  for(auto& spec:specs){
    std::vector<Component> components;
    collect_color_components(src,w,h,spec.r,spec.g,spec.b,spec.area,components);
    for(const Component& c:components)draw_candidate(spec.name,spec.sprite,c,"palette");
  }

  const bool verbose_collision_log=env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1";
  // Mesmo sem modo verboso, deixa um resumo periódico para diagnosticar
  // colisões sem adversário visível sem gerar um log por frame.
  const bool periodic_collision_log=(++g_rival_scan_frames%120u)==0u;
  if(verbose_collision_log||periodic_collision_log)
    log_line("rival_scan scanned="+std::to_string(scanned)+" rendered="+std::to_string(rendered)+
      " rejected_offroad="+std::to_string(rejected)+" generic_candidates="+std::to_string(generic_candidates.size())+
      " motion_tracks="+std::to_string(g_rival_motion_tracks.size()));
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
  g_road_scroll_phase=(g_road_scroll_phase+3u)%24u;
  // A geometria da pista e a coordenada de colisão do jogador vêm do Stella.
  // O controle só muda o comando enviado ao core; a renderização não inventa
  // uma posição lateral independente da hitbox original.
  const SourceRoadProfile source_road=build_source_road_profile(g_source_pixels,w,h);
  int track_curve=0;
  if(!detect_curve_from_source_profile(source_road,w,h,track_curve))
    track_curve=detect_curve(g_source_pixels,w,h);
  update_lane_state();
  draw_road(track_curve,source_road,w,h);
  Component player_source{};
  const bool player_detected_this_frame=find_player_component(g_source_pixels,w,h,player_source);
  int player_x=OUT_W/2,player_bottom=(int)SCENE_H;
  int player_width=PLAYER_SPRITE_WIDTH,player_height=88;
  if(player_detected_this_frame){
    g_player_anchor_miss_frames=0;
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
  }else if(g_have_player_anchor){
    // Tolera apenas um frame ausente para evitar tremulação, sem conservar por
    // muito tempo uma posição que já não corresponde à hitbox Stella.
    ++g_player_anchor_miss_frames;
    if(g_player_anchor_miss_frames>1)g_have_player_anchor=false;
  }
  if(g_have_player_anchor){
    player_bottom=project_source_y(g_last_player_source_bottom,h);
    // A posição horizontal do desenho vem SEMPRE do carro no frame atual do
    // Stella. O estado de faixa do proxy não pode deslocar o sprite à parte:
    // isso mostrava o carro num lugar enquanto a colisão real ocorria noutro.
    player_x=project_source_x(source_road,g_last_player_source_x,g_last_player_source_y,w,(unsigned)player_bottom,track_curve);
  }else{
    g_lane_drive_direction.store(0,std::memory_order_release);
    log_line("Aviso: carro do jogador não visível no frame Stella; sprite HD ocultado para evitar colisão fantasma visual.");
  }
  if(player_detected_this_frame){
    update_lane_steering_controller(source_road,g_last_player_source_x,g_last_player_source_y,
                                    w,h,track_curve);
  }
  const int steering_pose=g_lane_drive_direction.load(std::memory_order_acquire);
  Sprite& player=steering_pose<0?g_player_left:
                 steering_pose>0?g_player_right:g_player_straight;

  // O desenho HD pode ser maior que o sprite Atari, mas seu centro horizontal
  // nunca é corrigido pela faixa visual: permanece na coordenada real da hitbox.
  double player_road_left=0.0,player_road_right=0.0;
  if(output_road_bounds_at(source_road,(double)player_bottom,w,h,player_road_left,player_road_right)){
    const double lane_width=(player_road_right-player_road_left)/3.0;
    player_width=std::max(PLAYER_MIN_RENDER_WIDTH,
      std::min(PLAYER_SPRITE_WIDTH,(int)std::floor(lane_width*0.92)));
  }else{
    player_width=PLAYER_SPRITE_WIDTH;
  }
  // Mantém proporção do sprite original de Evolução; não reutiliza o tamanho
  // minúsculo do sprite de colisão Atari como tamanho final do carro HD.
  if(player.ready&&player.w>0&&player.h>0)
    player_height=std::max(42,std::min(120,(int)std::lround((double)player_width*(double)player.h/(double)player.w)));
  else
    player_height=std::max(48,(int)std::lround((double)player_width*0.58));

  if(env_string("UGEE_ENDURO_DEBUG_COLLISION")=="1"){
    const int left=player_x-player_width/2,top=player_bottom-player_height;
    log_line("collision_visual_box player output_bounds="+std::to_string(left)+","+std::to_string(top)+","+std::to_string(left+player_width)+","+std::to_string(player_bottom)+
      " output_size="+std::to_string(player_width)+"x"+std::to_string(player_height)+
      " lane="+std::to_string(g_lane_position)+" lane_target="+std::to_string(g_lane_target)+
      " source_anchor_x="+std::to_string(g_last_player_source_x)+
      " player_authority=stella_source_x");
  }
  if(g_have_player_anchor){
    draw_ground_shadow(player_x,player_bottom,player_width);
    draw_sprite(player,player_x,player_bottom,player_width,player_height);
  }
  // Os adversários são compostos depois do jogador. Quando um rival chega à
  // profundidade de contato, o monoposto HD não pode encobri-lo e criar a
  // impressão de colisão com um carro invisível. O filtro de componente acima
  // remove apenas a própria carroceria do jogador, não rivais sobrepostos.
  draw_rivals(g_source_pixels,w,h,track_curve,source_road,
              player_detected_this_frame?&player_source:nullptr,player_width);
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

  // As setas são convertidas em alvo de faixa e reaplicadas pelo controlador
  // de feedback; não as encaminha como evento bruto para evitar um segundo
  // caminho de direção que pudesse contornar o limite esquerda/centro/direita.
  const bool steering_key=(keycode==RETROK_LEFT||keycode==RETROK_RIGHT);
  if(!steering_key&&g_inner_keyboard_event&&g_inner_keyboard_event!=proxy_keyboard_event)
    g_inner_keyboard_event(down,keycode,character,modifiers);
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

  // Um novo comando é reconhecido quando a direção muda para qualquer lado
  // não neutro. A versão anterior só aceitava neutro -> direção; se o usuário
  // trocasse diretamente de RIGHT para LEFT entre duas leituras, o comando
  // esquerdo era perdido e o carro parecia preso às faixas central/direita.
  // Manter a mesma tecla pressionada continua gerando apenas uma troca.
  const bool new_direction_press = direction!=0 && direction!=g_input_previous_direction;
  if(new_direction_press){
    g_pending_lane_shift.fetch_add(direction,std::memory_order_release);
    // O comando muda o alvo discreto. A direção física é então mantida pelo
    // controlador de feedback até o X real do Stella alcançar a faixa alvo.
    log_line(std::string("Entrada de direção detectada no frontend: ")+
      (direction<0?"ESQUERDA":"DIREITA")+
      " previous="+std::to_string(g_input_previous_direction)+
      "; target_at_request="+std::to_string(g_lane_target)+
      "; steering=feedback_until_lane_center");
  }
  if(direction!=g_input_previous_direction){
    log_line(std::string("Estado das setas: left=")+(left?"1":"0")+" right="+(right?"1":"0")+
      " direction="+std::to_string(direction));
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
  const int16_t value=g_front_input_state?g_front_input_state(port,device,index,id):0;
  const int lane_drive=g_lane_drive_direction.load(std::memory_order_acquire);
  if(device==RETRO_DEVICE_ANALOG && index==RETRO_DEVICE_INDEX_ANALOG_LEFT && id==RETRO_DEVICE_ID_ANALOG_X){
    // O eixo físico/teclado seleciona a faixa no input_poll. O core recebe a
    // correção calculada pela posição real do carro, não um pulso curto perdido.
    return (int16_t)(lane_drive*32767);
  }
  if(device==RETRO_DEVICE_JOYPAD){
    if(id==RETRO_DEVICE_ID_JOYPAD_LEFT)return lane_drive<0?1:0;
    if(id==RETRO_DEVICE_ID_JOYPAD_RIGHT)return lane_drive>0?1:0;
    if(id==RETRO_DEVICE_ID_JOYPAD_B){
      // No Enduro, o botão Fire é o acelerador. Z também é injetado como RetroPad B.
      return (g_key_z.load(std::memory_order_relaxed)||
              g_polled_key_z.load(std::memory_order_relaxed)||value!=0)?1:0;
    }
  }
  if(device==RETRO_DEVICE_KEYBOARD){
    if(id==RETROK_LEFT)return lane_drive<0?1:0;
    if(id==RETROK_RIGHT)return lane_drive>0?1:0;
    if(id==RETROK_z)return (g_key_z.load(std::memory_order_relaxed)||
                             g_polled_key_z.load(std::memory_order_relaxed))?1:0;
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
 g_lane_drive_direction.store(0,std::memory_order_release);
 g_last_lane_controller_target=99; g_last_lane_controller_direction=99;
 g_have_player_anchor=false; g_player_anchor_miss_frames=0; g_last_player_source_x=0.0; g_last_player_source_y=0.0; g_last_player_source_bottom=0.0; g_last_player_width=PLAYER_SPRITE_WIDTH; g_last_player_source_height=PLAYER_SPRITE_WIDTH;
 g_lane_target=0; g_lane_position=0.0; g_lane_start=0.0; g_lane_transition_elapsed=LANE_TRANSITION_FRAMES; g_lane_transition_direction=0;
 g_road_scroll_phase=0; g_rival_scan_frames=0; g_rival_motion_tracks.clear();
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
UGEE_EXPORT void retro_reset(void){
 if(open_inner_core()&&g_core.reset)g_core.reset();
 g_lane_target=0; g_lane_position=0.0; g_lane_start=0.0;
 g_lane_transition_elapsed=LANE_TRANSITION_FRAMES; g_lane_transition_direction=0;
 g_player_anchor_miss_frames=0;
 g_have_player_anchor=false; g_road_scroll_phase=0; g_rival_scan_frames=0; g_rival_motion_tracks.clear();
 g_pending_lane_shift.store(0,std::memory_order_relaxed);
}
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
