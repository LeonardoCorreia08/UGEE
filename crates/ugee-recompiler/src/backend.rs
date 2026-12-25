use crate::{error::RecompilerError, model::{ConsoleTarget, IrFunction, IrOp, IrType}};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HostAbi { WindowsX64, SystemV }

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NativeCode {
    pub architecture: String,
    pub abi: HostAbi,
    pub guest_target: ConsoleTarget,
    pub entry_offset: u64,
    pub guest_entry: u64,
    pub code: Vec<u8>,
    pub context_register_count: u8,
    pub memory_pointer_offset: u32,
    pub memory_length_offset: u32,
    pub register_array_offset: u32,
    pub flags_register_index: Option<u8>,
    pub warnings: Vec<String>,
}

/// Layout do estado exigido pelo bloco nativo:
/// offset 0 = ponteiro para memória convidada; 8 = tamanho; 16 = 40 registradores u64.
pub const CONTEXT_MEMORY_POINTER_OFFSET: u32 = 0;
pub const CONTEXT_MEMORY_LENGTH_OFFSET: u32 = 8;
pub const CONTEXT_REGISTERS_OFFSET: u32 = 16;
pub const CONTEXT_REGISTER_COUNT: u8 = 40;

pub(crate) struct Emitter { pub(crate) code: Vec<u8>, pub(crate) fail_jumps: Vec<usize> }
impl Emitter {
    pub(crate) fn new() -> Self { Self { code: Vec::new(), fail_jumps: Vec::new() } }
    pub(crate) fn bytes(&mut self, b: &[u8]) { self.code.extend_from_slice(b); }
    pub(crate) fn u32(&mut self, v:u32) { self.bytes(&v.to_le_bytes()); }
    pub(crate) fn u64(&mut self, v:u64) { self.bytes(&v.to_le_bytes()); }
    pub(crate) fn mov_rax_imm(&mut self, v:u64) { self.bytes(&[0x48,0xB8]); self.u64(v); }
    // RBP-8 guarda R12; os slots IR começam em RBP-16.
    pub(crate) fn local_disp(id:u32) -> u32 { (-((i64::from(id) + 1) * 8)) as i32 as u32 }
    pub(crate) fn load_local_rax(&mut self, id:u32) { self.bytes(&[0x48,0x8B,0x85]); self.u32(Self::local_disp(id)); }
    pub(crate) fn load_local_rcx(&mut self, id:u32) { self.bytes(&[0x48,0x8B,0x8D]); self.u32(Self::local_disp(id)); }
    pub(crate) fn load_local_r10(&mut self, id:u32) { self.bytes(&[0x4C,0x8B,0x95]); self.u32(Self::local_disp(id)); }
    pub(crate) fn store_local_rax(&mut self, id:u32) { self.bytes(&[0x48,0x89,0x85]); self.u32(Self::local_disp(id)); }
    pub(crate) fn store_local_r10(&mut self, id:u32) { self.bytes(&[0x4C,0x89,0x95]); self.u32(Self::local_disp(id)); }
    pub(crate) fn load_context_rax(&mut self, offset:u32) { self.bytes(&[0x49,0x8B,0x84,0x24]); self.u32(offset); }
    pub(crate) fn store_context_rax(&mut self, offset:u32) { self.bytes(&[0x49,0x89,0x84,0x24]); self.u32(offset); }
    pub(crate) fn epilogue(&mut self, local_size:u32) { self.bytes(&[0x48,0x81,0xC4]); self.u32(local_size); self.bytes(&[0x41,0x5C,0x5D,0xC3]); }
    pub(crate) fn fail_jump(&mut self, opcode:u8) { self.bytes(&[0x0F,opcode]); self.fail_jumps.push(self.code.len()); self.u32(0); }
}

fn register_index(target:ConsoleTarget, name:&str)->Option<u8> {
    match target {
        ConsoleTarget::Psx => crate::platforms::psx::backend::register_index(name),
        ConsoleTarget::Snes => crate::platforms::snes::backend::register_index(name),
        ConsoleTarget::Atari2600 => crate::platforms::atari2600::backend::register_index(name),
    }
}
fn reg_offset(target:ConsoleTarget,name:&str)->Result<u32,RecompilerError> {
    let idx=register_index(target,name).ok_or_else(||RecompilerError::Unsupported(format!("registrador convidado '{name}' não possui slot no contexto")))?;
    Ok(CONTEXT_REGISTERS_OFFSET + idx as u32*8)
}

fn normalize(emit:&mut Emitter,ty:&IrType) {
    match ty {
        IrType::I1 => emit.bytes(&[0x48,0x83,0xE0,0x01]),
        IrType::I8 => emit.bytes(&[0x0F,0xB6,0xC0]),
        IrType::I16 => emit.bytes(&[0x0F,0xB7,0xC0]),
        IrType::I32 => emit.bytes(&[0x89,0xC0]),
        IrType::I64|IrType::Ptr => {},
    }
}
fn emit_epilogue_return(emit:&mut Emitter,local_size:u32,pc:u64) {
    emit.bytes(&[0xB8]); emit.u32(pc as u32); emit.epilogue(local_size);
}

pub fn generate_x86_64(function:&IrFunction,target:ConsoleTarget,abi:HostAbi)->Result<NativeCode,RecompilerError> {
    if target == ConsoleTarget::Atari2600 {
        return Err(RecompilerError::Unsupported(
            "backend nativo MOS 6507 ainda não está disponível; a análise Atari 2600 permanece somente leitura".into()
        ));
    }
    crate::optimize::validate_ir(function)?;
    for value in &function.values {
        if value.id == 0 {
            return Err(RecompilerError::InvalidFormat("ID zero é reservado e não pode ser usado como slot da IR".into()));
        }
        match &value.op {
            IrOp::Load { bits, .. } | IrOp::Store { bits, .. } if !matches!(*bits, 8 | 16 | 32 | 64) => {
                return Err(RecompilerError::InvalidFormat(format!("largura de acesso à memória inválida: {bits} bits")));
            }
            _ => {}
        }
    }
    let max_id=function.values.iter().map(|v|v.id).max().unwrap_or(0);
    if max_id > (i32::MAX as u32 / 8).saturating_sub(1) {
        return Err(RecompilerError::InvalidConfiguration("índice da IR excede o deslocamento local x86-64".into()));
    }
    let local_bytes=(max_id as u64 + 1).checked_mul(8).ok_or_else(||RecompilerError::InvalidConfiguration("IR grande demais para o frame nativo".into()))?;
    let local_size=u32::try_from((local_bytes+15)/16*16).map_err(|_|RecompilerError::InvalidConfiguration("frame nativo excede 4 GiB".into()))?;
    let mut e=Emitter::new();
    e.bytes(&[0x55,0x48,0x89,0xE5,0x41,0x54,0x48,0x81,0xEC]); e.u32(local_size);
    match abi { HostAbi::WindowsX64=>e.bytes(&[0x49,0x89,0xCC]), HostAbi::SystemV=>e.bytes(&[0x49,0x89,0xFC]) } // r12 = ctx
    let types:std::collections::HashMap<u32,IrType>=function.values.iter().map(|v|(v.id,v.ty.clone())).collect();
    let mut terminated=false;
    for value in &function.values {
        match &value.op {
            IrOp::Const{value:v}=>{e.mov_rax_imm(*v as u64);e.store_local_rax(value.id);}
            IrOp::ReadRegister{register}=>{
                if crate::platforms::psx::backend::is_zero_register(register) && target==ConsoleTarget::Psx { e.bytes(&[0x31,0xC0]); }
                else { e.load_context_rax(reg_offset(target,register)?); }
                normalize(&mut e,&value.ty);e.store_local_rax(value.id);
            }
            IrOp::WriteRegister{register,value:source}=>{
                if target==ConsoleTarget::Psx && crate::platforms::psx::backend::is_zero_register(register) { continue; }
                let ty=types.get(source).unwrap_or(&IrType::I64);
                if target==ConsoleTarget::Snes && register=="A" && *ty==IrType::I8 {
                    crate::platforms::snes::backend::emit_accumulator_low_byte(&mut e,*source);
                } else {
                    e.load_local_rax(*source); normalize(&mut e,ty);
                    e.store_context_rax(reg_offset(target,register)?);
                }
            }
            IrOp::Add{lhs,rhs}|IrOp::Sub{lhs,rhs}|IrOp::And{lhs,rhs}|IrOp::Or{lhs,rhs}|IrOp::Xor{lhs,rhs}=>{
                e.load_local_rax(*lhs);e.load_local_r10(*rhs);
                match &value.op { IrOp::Add{..}=>e.bytes(&[0x4C,0x01,0xD0]),IrOp::Sub{..}=>e.bytes(&[0x4C,0x29,0xD0]),IrOp::And{..}=>e.bytes(&[0x4C,0x21,0xD0]),IrOp::Or{..}=>e.bytes(&[0x4C,0x09,0xD0]),_=>e.bytes(&[0x4C,0x31,0xD0]) }
                normalize(&mut e,&value.ty);e.store_local_rax(value.id);
            }
            IrOp::Shl{value:source,amount}|IrOp::Shr{value:source,amount}|IrOp::Sar{value:source,amount}=>{
                e.load_local_rax(*source);e.load_local_r10(*amount);e.bytes(&[0x4C,0x89,0xD1]);
                let opcode=match &value.op { IrOp::Shl{..}=>0xE0,IrOp::Shr{..}=>0xE8,_=>0xF8 };
                match types.get(source).unwrap_or(&IrType::I64) {
                    IrType::I8|IrType::I1=>e.bytes(&[0xD2,opcode]),
                    IrType::I16=>e.bytes(&[0x66,0xD3,opcode]),
                    IrType::I32=>e.bytes(&[0xD3,opcode]),
                    IrType::I64|IrType::Ptr=>e.bytes(&[0x48,0xD3,opcode]),
                }
                normalize(&mut e,&value.ty);e.store_local_rax(value.id);
            }
            IrOp::Mul{lhs,rhs}=>{e.load_local_rax(*lhs);e.load_local_r10(*rhs);e.bytes(&[0x49,0x0F,0xAF,0xC2]);normalize(&mut e,&value.ty);e.store_local_rax(value.id);}
            IrOp::Unary{operation, value:source}=>{
                e.load_local_rax(*source);
                match operation.as_str(){
                    "not"=>e.bytes(&[0x48,0xF7,0xD0]),
                    "neg"=>e.bytes(&[0x48,0xF7,0xD8]),
                    "zext8"=>e.bytes(&[0x0F,0xB6,0xC0]),
                    "zext16"=>e.bytes(&[0x0F,0xB7,0xC0]),
                    "zext32"=>e.bytes(&[0x25,0x01,0x00,0x00,0x00]),
                    "sext8"=>e.bytes(&[0x0F,0xBE,0xC0]),
                    "sext16"=>e.bytes(&[0x0F,0xBF,0xC0]),
                    _=>return Err(RecompilerError::Unsupported(format!("unário IR '{operation}' não possui lowering x86-64")))
                }
                normalize(&mut e,&value.ty);e.store_local_rax(value.id);
            }
            IrOp::CompareCondition{condition,lhs,rhs}=>{
                e.load_local_rax(*lhs);e.load_local_r10(*rhs);
                match types.get(lhs).unwrap_or(&IrType::I64) {
                    IrType::I1|IrType::I8=>e.bytes(&[0x44,0x38,0xD0]),
                    IrType::I16=>e.bytes(&[0x66,0x44,0x39,0xD0]),
                    IrType::I32=>e.bytes(&[0x44,0x39,0xD0]),
                    IrType::I64|IrType::Ptr=>e.bytes(&[0x4C,0x39,0xD0]),
                }
                let cc=match condition.as_str(){"eq"=>0x94,"ne"=>0x95,"signed_lt"=>0x9C,"signed_gt"=>0x9F,"signed_le"=>0x9E,"signed_ge"=>0x9D,"unsigned_lt"=>0x92,"unsigned_gt"=>0x97,"unsigned_le"=>0x96,"unsigned_ge"=>0x93,_=>return Err(RecompilerError::Unsupported(format!("condição de comparação '{condition}' sem lowering")))};
                e.bytes(&[0x41,0x0F,cc,0xC2,0x45,0x0F,0xB6,0xD2]);e.store_local_r10(value.id);
            }
            IrOp::Load{..}=>return Err(RecompilerError::Unsupported("leitura da memória convidada exige o barramento do console; bloco encaminhado ao runtime de referência para preservar espelhamento e efeitos de hardware".into())),
            IrOp::Store{..}=>return Err(RecompilerError::Unsupported("escrita da memória convidada exige o barramento do console; bloco encaminhado ao runtime de referência para preservar espelhamento e efeitos de hardware".into())),
            IrOp::ReadFlag{flag}=>{
                if target!=ConsoleTarget::Snes {return Err(RecompilerError::Unsupported("flags 65816 não existem no contexto MIPS".into()));}
                let bit=crate::platforms::snes::backend::flag_bit(flag).ok_or_else(||RecompilerError::Unsupported(format!("flag 65816 desconhecida: {flag}")))?;
                e.load_context_rax(reg_offset(target,"P")?);e.bytes(&[0x48,0xC1,0xE8,bit,0x48,0x83,0xE0,0x01]);e.store_local_rax(value.id);
            }
            IrOp::SetNzFlags{value:source,bits}=>{ if target!=ConsoleTarget::Snes { return Err(RecompilerError::Unsupported("SetNzFlags só é válido para o estado 65816".into())); } crate::platforms::snes::backend::emit_set_nz(&mut e,*source,*bits)?; },
            IrOp::WriteFlag{flag,value:source}=>{
                if target!=ConsoleTarget::Snes { return Err(RecompilerError::Unsupported("flags 65816 não existem no contexto MIPS".into())); }
                let bit=crate::platforms::snes::backend::flag_bit(flag).ok_or_else(||RecompilerError::Unsupported(format!("flag 65816 desconhecida: {flag}")))?;
                let p=reg_offset(target,"P")?;
                e.load_context_rax(p);
                e.load_local_r10(*source);
                e.bytes(&[0x41,0x83,0xE2,0x01]);
                if bit!=0 { e.bytes(&[0x41,0xC1,0xE2,bit]); }
                e.bytes(&[0x25]); e.u32(!(1u32<<bit));
                e.bytes(&[0x4C,0x09,0xD0]);
                e.store_context_rax(p);
            }
            IrOp::BranchIf{condition,target:dest,fallthrough}=>{
                e.load_local_r10(*condition);
                e.bytes(&[0xB8]); e.u32(*dest as u32); // EAX = destino
                e.bytes(&[0x41,0xBB]); e.u32(*fallthrough as u32); // R11D = continuação
                e.bytes(&[0x45,0x85,0xD2,0x41,0x0F,0x44,0xC3]); // se condição zero, EAX = R11D
                e.epilogue(local_size);terminated=true;break;
            }
            IrOp::Branch{target:dest}=>{emit_epilogue_return(&mut e,local_size,*dest);terminated=true;break;}
            IrOp::Call{target:dest}=>{
                if target==ConsoleTarget::Snes {return Err(RecompilerError::Unsupported("CALL 65816 exige empilhar endereço de retorno no stack do console".into()));}
                emit_epilogue_return(&mut e,local_size,*dest);terminated=true;break;
            }
            IrOp::BranchIndirect{target:source}|IrOp::CallIndirect{target:source}=>{e.load_local_rax(*source);e.bytes(&[0x89,0xC0]);e.epilogue(local_size);terminated=true;break;}
            IrOp::Return=>{
                if target==ConsoleTarget::Snes {return Err(RecompilerError::Unsupported("retorno 65816 depende da stack e do banco de programa".into()));}
                e.load_context_rax(reg_offset(target,"r31")?);e.bytes(&[0x89,0xC0]);e.epilogue(local_size);terminated=true;break;
            }
            IrOp::Nop=>e.bytes(&[0x90]),
            IrOp::Alu{operation,lhs,rhs,width,carry_in,decimal}=>{
                if target!=ConsoleTarget::Snes { return Err(RecompilerError::Unsupported("ALU 65816 não pode ser aplicada ao contexto MIPS".into())); } crate::platforms::snes::backend::emit_alu(&mut e,operation,*lhs,*rhs,*carry_in,*width,*decimal,value.id)?;
                normalize(&mut e,&value.ty);
            }
            IrOp::Div{..}|IrOp::Compare{..}|IrOp::Unsupported{..}=>{
                let label=match &value.op {IrOp::Alu{operation,..}=>format!("ALU {operation}"),IrOp::Unsupported{mnemonic,bytes}=>format!("instrução {mnemonic} ({})",bytes.iter().map(|b|format!("{b:02X}")).collect::<Vec<_>>().join(" ")),_=>format!("operação {:?}",value.op)};
                return Err(RecompilerError::Unsupported(format!("{} não possui lowering x86-64",label)));
            }
        }
    }
    if !terminated { emit_epilogue_return(&mut e,local_size,function.fallthrough_pc); }
    if !e.fail_jumps.is_empty() {
        let fail_label=e.code.len(); e.bytes(&[0xB8]);e.u32(u32::MAX);e.epilogue(local_size);
        for patch in e.fail_jumps { let after=patch+4; let rel=(fail_label as i64-after as i64) as i32; e.code[patch..patch+4].copy_from_slice(&rel.to_le_bytes()); }
    }
    Ok(NativeCode {architecture:"x86_64".into(),abi,guest_target:target,entry_offset:0,guest_entry:function.entry,code:e.code,
        context_register_count:CONTEXT_REGISTER_COUNT,memory_pointer_offset:CONTEXT_MEMORY_POINTER_OFFSET,memory_length_offset:CONTEXT_MEMORY_LENGTH_OFFSET,
        register_array_offset:CONTEXT_REGISTERS_OFFSET,flags_register_index:if target==ConsoleTarget::Snes{Some(8)}else{None},warnings:vec!["Código nativo de bloco: o dispatcher do runtime deve invocar o bloco indicado pelo PC retornado.".into(),
        "O ponteiro de memória deve representar o espaço de endereçamento convidado configurado; acessos possuem verificação de limites.".into()] })
}



#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{IrValue};

    #[test]
    fn generates_snes_flag_writes_and_integer_extensions() {
        let function = IrFunction {
            name: "snes_flags_extensions".into(),
            entry: 0x8000,
            fallthrough_pc: 0x8004,
            values: vec![
                IrValue { id: 1, ty: IrType::I32, op: IrOp::Const { value: -1 } },
                IrValue { id: 2, ty: IrType::I32, op: IrOp::Unary { operation: "sext8".into(), value: 1 } },
                IrValue { id: 3, ty: IrType::I1, op: IrOp::Const { value: 1 } },
                IrValue { id: 4, ty: IrType::I1, op: IrOp::WriteFlag { flag: "C".into(), value: 3 } },
                IrValue { id: 5, ty: IrType::I1, op: IrOp::ReadFlag { flag: "C".into() } },
                IrValue { id: 6, ty: IrType::I32, op: IrOp::Unary { operation: "zext32".into(), value: 5 } },
                IrValue { id: 7, ty: IrType::I1, op: IrOp::WriteRegister { register: "A".into(), value: 2 } },
            ],
            block_ids: vec![0],
            warnings: vec![],
        };
        let native = generate_x86_64(&function, ConsoleTarget::Snes, HostAbi::WindowsX64).unwrap();
        assert!(native.code.windows(3).any(|bytes| bytes == [0x0F, 0xBE, 0xC0]));
        assert!(native.code.windows(4).any(|bytes| bytes == [0x41, 0x83, 0xE2, 0x01]));
        assert!(native.code.len() > 64);
    }

    #[test]
    fn generates_zero_extension_to_eight_bit_guest_value() {
        let function = IrFunction {
            name: "zext8_guest_value".into(),
            entry: 0x8000,
            fallthrough_pc: 0x8001,
            values: vec![
                IrValue { id: 1, ty: IrType::I1, op: IrOp::Const { value: 1 } },
                IrValue { id: 2, ty: IrType::I8, op: IrOp::Unary { operation: "zext8".into(), value: 1 } },
            ],
            block_ids: vec![0],
            warnings: vec![],
        };
        let native = generate_x86_64(&function, ConsoleTarget::Snes, HostAbi::WindowsX64).unwrap();
        assert!(native.code.windows(3).any(|bytes| bytes == [0x0F, 0xB6, 0xC0]));
    }

    #[test]
    fn refuses_snes_flags_in_psx_context() {
        let function = IrFunction {
            name: "invalid_psx_flag".into(),
            entry: 0x8001_0000,
            fallthrough_pc: 0x8001_0004,
            values: vec![
                IrValue { id: 1, ty: IrType::I1, op: IrOp::Const { value: 1 } },
                IrValue { id: 2, ty: IrType::I1, op: IrOp::WriteFlag { flag: "C".into(), value: 1 } },
            ],
            block_ids: vec![0],
            warnings: vec![],
        };
        assert!(matches!(
            generate_x86_64(&function, ConsoleTarget::Psx, HostAbi::WindowsX64),
            Err(RecompilerError::Unsupported(message)) if message.contains("flags 65816")
        ));
    }
}
