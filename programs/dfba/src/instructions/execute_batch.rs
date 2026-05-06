use crate::{
    errors::ErrorCode,
    instructions::helpers::{
        create_pda, parse_u64_arg, read_auction_state, read_order_queue, require_signer,
        require_system_program, validate_pda, write_auction_result, write_auction_state,
        write_order_queue,
    },
    processor::auction::execute_auction,
    state::{AuctionResult, AuctionType},
    AUCTION_RESULT_SPACE,
};
use pinocchio::{
    account_info::AccountInfo,
    program_error::ProgramError,
    pubkey::Pubkey,
    sysvars::{clock::Clock, Sysvar},
    ProgramResult,
};

pub(crate) fn process_execute_batch(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let [auction_state_account, bid_queue_account, ask_queue_account, result_account, authority, system_program, ..] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    require_signer(authority)?;
    require_system_program(system_program)?;
    validate_pda(auction_state_account, &[b"auction_state"])?;
    validate_pda(bid_queue_account, &[b"bid_queue"])?;
    validate_pda(ask_queue_account, &[b"ask_queue"])?;

    let batch_id = parse_u64_arg(data)?;
    let batch_id_bytes = batch_id.to_le_bytes();
    create_pda(
        authority,
        result_account,
        program_id,
        &[b"result", batch_id_bytes.as_ref()],
        AUCTION_RESULT_SPACE,
    )?;

    let mut auction_state = read_auction_state(auction_state_account)?;
    let mut bid_queue = read_order_queue(bid_queue_account)?;
    let mut ask_queue = read_order_queue(ask_queue_account)?;

    let clock = Clock::get()?;
    let next_allowed_slot = auction_state
        .last_batch_slot
        .checked_add(auction_state.batch_interval)
        .ok_or(ProgramError::ArithmeticOverflow)?;
    if clock.slot < next_allowed_slot {
        return Err(ErrorCode::TooEarlyToExecute.into());
    }

    let (bid_price, bid_volume) = execute_auction(&mut bid_queue.orders, AuctionType::Bid)?;
    let (ask_price, ask_volume) = execute_auction(&mut ask_queue.orders, AuctionType::Ask)?;

    auction_state.last_batch_slot = clock.slot;
    auction_state.batch_counter = auction_state
        .batch_counter
        .checked_add(1)
        .ok_or(ProgramError::ArithmeticOverflow)?;

    let result = AuctionResult {
        batch_id: auction_state.batch_counter,
        bid_clearing_price: bid_price,
        bid_volume,
        ask_clearing_price: ask_price,
        ask_volume,
        timestamp: clock.unix_timestamp,
    };

    bid_queue
        .orders
        .retain(|order| order.is_active && order.filled_quantity < order.quantity);
    ask_queue
        .orders
        .retain(|order| order.is_active && order.filled_quantity < order.quantity);

    write_auction_state(auction_state_account, &auction_state)?;
    write_order_queue(bid_queue_account, &bid_queue)?;
    write_order_queue(ask_queue_account, &ask_queue)?;
    write_auction_result(result_account, &result)
}
