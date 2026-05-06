pub mod errors;
pub mod instructions;
pub mod processor;
pub mod state;

use core::mem::MaybeUninit;

pub(crate) const UNINIT_BYTE: MaybeUninit<u8> = MaybeUninit::<u8>::uninit();

/// Write `source` bytes into a `MaybeUninit<u8>` destination slice.
#[inline(always)]
pub(crate) fn write_bytes(destination: &mut [MaybeUninit<u8>], source: &[u8]) {
    for (d, s) in destination.iter_mut().zip(source.iter()) {
        d.write(*s);
    }
}

use instructions::{
    process_cancel_all_and_post_new_orders, process_cancel_all_orders, process_execute_batch,
    process_initialize, process_initialize_result, process_place_multiple_orders,
    process_place_order,
};
use pinocchio::{
    account_info::AccountInfo,
    entrypoint,
    program_error::ProgramError,
    pubkey::{pubkey_eq, Pubkey},
    ProgramResult,
};

entrypoint!(process_instruction);

pub const ID: Pubkey = [
    98, 14, 17, 130, 141, 56, 230, 218, 157, 2, 78, 196, 178, 53, 3, 186, 22, 184, 222, 243, 101,
    18, 87, 94, 202, 56, 253, 100, 215, 152, 249, 58,
];

pub(crate) const DISCRIMINATOR_LEN: usize = 8;
pub(crate) const ORDER_LEN: usize = 75;
pub(crate) const PLACE_ORDER_PARAMS_LEN: usize = 18;
pub(crate) const AUCTION_STATE_SPACE: usize = DISCRIMINATOR_LEN + 32 + 8 + 8 + 8 + 1;
pub(crate) const ORDER_QUEUE_SPACE: usize = DISCRIMINATOR_LEN + 1 + 4 + 4 + (85 * 120);
pub(crate) const AUCTION_RESULT_SPACE: usize = DISCRIMINATOR_LEN + 8 + 8 + 8 + 8 + 8 + 8;

const IX_INITIALIZE: [u8; 8] = [175, 175, 109, 31, 13, 152, 155, 237];
const IX_PLACE_ORDER: [u8; 8] = [51, 194, 155, 175, 109, 130, 96, 106];
const IX_PLACE_MULTIPLE_ORDERS: [u8; 8] = [12, 44, 82, 108, 22, 209, 74, 186];
const IX_CANCEL_ALL_ORDERS: [u8; 8] = [196, 83, 243, 171, 17, 100, 160, 143];
const IX_CANCEL_ALL_AND_POST_NEW_ORDERS: [u8; 8] = [224, 221, 134, 170, 113, 156, 238, 117];
const IX_INITIALIZE_RESULT: [u8; 8] = [150, 212, 176, 141, 183, 117, 137, 138];
const IX_EXECUTE_BATCH: [u8; 8] = [112, 159, 211, 51, 238, 70, 212, 60];

pub(crate) const ACCOUNT_AUCTION_STATE: [u8; 8] = [252, 227, 205, 147, 72, 64, 250, 126];
pub(crate) const ACCOUNT_ORDER_QUEUE: [u8; 8] = [190, 69, 194, 176, 26, 115, 144, 53];
pub(crate) const ACCOUNT_AUCTION_RESULT: [u8; 8] = [182, 105, 71, 113, 228, 147, 117, 135];

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    instruction_data: &[u8],
) -> ProgramResult {
    if !pubkey_eq(program_id, &ID) {
        return Err(ProgramError::IncorrectProgramId);
    }
    if instruction_data.len() < DISCRIMINATOR_LEN {
        return Err(ProgramError::InvalidInstructionData);
    }

    let (disc, data) = instruction_data.split_at(DISCRIMINATOR_LEN);
    match disc {
        d if d == IX_INITIALIZE => process_initialize(program_id, accounts, data),
        d if d == IX_PLACE_ORDER => process_place_order(accounts, data),
        d if d == IX_PLACE_MULTIPLE_ORDERS => process_place_multiple_orders(accounts, data),
        d if d == IX_CANCEL_ALL_ORDERS => process_cancel_all_orders(accounts),
        d if d == IX_CANCEL_ALL_AND_POST_NEW_ORDERS => {
            process_cancel_all_and_post_new_orders(accounts, data)
        }
        d if d == IX_INITIALIZE_RESULT => process_initialize_result(program_id, accounts, data),
        d if d == IX_EXECUTE_BATCH => process_execute_batch(program_id, accounts, data),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
