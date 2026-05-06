use crate::{
    instructions::helpers::{
        create_pda, parse_u64_arg, require_signer, require_system_program, write_auction_state,
        write_order_queue,
    },
    state::{AuctionState, AuctionType, OrderQueue},
    AUCTION_STATE_SPACE, ORDER_QUEUE_SPACE,
};
use pinocchio::{
    account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey, ProgramResult,
};
use std::vec::Vec;

pub(crate) fn process_initialize(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let [auction_state, bid_queue, ask_queue, authority, system_program, ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    require_signer(authority)?;
    require_system_program(system_program)?;

    let batch_interval = parse_u64_arg(data)?;

    create_pda(
        authority,
        auction_state,
        program_id,
        &[b"auction_state"],
        AUCTION_STATE_SPACE,
    )?;
    create_pda(
        authority,
        bid_queue,
        program_id,
        &[b"bid_queue"],
        ORDER_QUEUE_SPACE,
    )?;
    create_pda(
        authority,
        ask_queue,
        program_id,
        &[b"ask_queue"],
        ORDER_QUEUE_SPACE,
    )?;

    write_auction_state(
        auction_state,
        &AuctionState {
            authority: *authority.key(),
            batch_interval,
            last_batch_slot: 0,
            batch_counter: 0,
            is_paused: false,
        },
    )?;
    write_order_queue(
        bid_queue,
        &OrderQueue {
            auction_type: AuctionType::Bid,
            orders: Vec::new(),
            max_orders: 85,
        },
    )?;
    write_order_queue(
        ask_queue,
        &OrderQueue {
            auction_type: AuctionType::Ask,
            orders: Vec::new(),
            max_orders: 85,
        },
    )
}
